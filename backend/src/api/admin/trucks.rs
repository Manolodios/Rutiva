//! Admin trucks CRUD + driver assignment (/api/v1/admin/trucks/*).

use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::ActiveStaffUser;
use crate::core::geo::{local_today, utcnow};
use crate::db::{DbParam, DbPool};
use crate::error::{AppError, JsonBody, PathParam};
use crate::models::{Role, RouteStatus};
use crate::schemas::Message;
use crate::schemas::admin::{
    ImportResult, PatchField, TruckCreate, TruckOut, TruckUpdate, UserBrief,
};
use crate::services::imports::{self, ImportErr};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_trucks).post(create_truck))
        .route("/template.csv", get(download_template))
        .route(
            "/import",
            post(import_trucks).layer(DefaultBodyLimit::max(10 * 1024 * 1024)),
        )
        .route("/{truck_id}", axum::routing::patch(update_truck).delete(deactivate_truck))
}

async fn validate_driver(db: &DbPool, company_id: Uuid, driver_id: Uuid) -> Result<(), AppError> {
    let row = db
        .fetch_optional(
            "SELECT id FROM users
             WHERE id = $1 AND company_id = $2 AND role = 'DRIVER' AND is_active = $3",
            &[
                DbParam::Uuid(driver_id),
                DbParam::Uuid(company_id),
                DbParam::Bool(true),
            ],
        )
        .await?;
    if row.is_none() {
        return Err(AppError::unprocessable(
            "Conductor inválido o inactivo.",
            "INVALID_DRIVER",
        ));
    }
    Ok(())
}

async fn today_status_map(
    db: &DbPool,
    company_id: Uuid,
    tz_name: &str,
) -> Result<HashMap<Uuid, RouteStatus>, sqlx::Error> {
    let rows = db
        .fetch_all(
            "SELECT truck_id, status FROM routes WHERE company_id = $1 AND route_date = $2",
            &[
                DbParam::Uuid(company_id),
                DbParam::Date(local_today(tz_name)),
            ],
        )
        .await?;
    let mut map = HashMap::new();
    for r in rows {
        map.insert(
            r.get_uuid("truck_id"),
            RouteStatus::from_db(&r.get_str("status")),
        );
    }
    Ok(map)
}

async fn fetch_truck_out(
    db: &DbPool,
    company_id: Uuid,
    truck_id: Uuid,
    tz_name: &str,
) -> Result<Option<TruckOut>, sqlx::Error> {
    let row = db
        .fetch_optional(
            "SELECT t.id, t.license_plate, t.model, t.is_active,
                    u.id AS uid, u.user_cedula, u.full_name, u.role
             FROM trucks t
             LEFT JOIN users u ON u.id = t.assigned_driver_id
             WHERE t.id = $1 AND t.company_id = $2",
            &[DbParam::Uuid(truck_id), DbParam::Uuid(company_id)],
        )
        .await?;
    let Some(r) = row else {
        return Ok(None);
    };
    let status_map = today_status_map(db, company_id, tz_name).await?;
    let tid = r.get_uuid("id");
    let driver = r.get_opt_uuid("uid").map(|uid| UserBrief {
        id: uid,
        user_cedula: r.get_str("user_cedula"),
        full_name: r.get_str("full_name"),
        role: Role::from_db(&r.get_str("role")),
    });
    Ok(Some(TruckOut {
        id: tid,
        license_plate: r.get_str("license_plate"),
        model: r.get_opt_str("model"),
        is_active: r.get_bool("is_active"),
        assigned_driver: driver,
        has_route_today: status_map.contains_key(&tid),
        route_status_today: status_map.get(&tid).copied(),
    }))
}

async fn list_trucks(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
) -> Result<Json<Vec<TruckOut>>, AppError> {
    let rows = state
        .db
        .fetch_all(
            "SELECT t.id, t.license_plate, t.model, t.is_active,
                    u.id AS uid, u.user_cedula, u.full_name, u.role
             FROM trucks t
             LEFT JOIN users u ON u.id = t.assigned_driver_id
             WHERE t.company_id = $1
             ORDER BY t.license_plate",
            &[DbParam::Uuid(user.company_id)],
        )
        .await?;
    let status_map =
        today_status_map(&state.db, user.company_id, &state.settings.report_timezone).await?;

    let out = rows
        .into_iter()
        .map(|r| {
            let tid = r.get_uuid("id");
            let driver = r.get_opt_uuid("uid").map(|uid| UserBrief {
                id: uid,
                user_cedula: r.get_str("user_cedula"),
                full_name: r.get_str("full_name"),
                role: Role::from_db(&r.get_str("role")),
            });
            TruckOut {
                id: tid,
                license_plate: r.get_str("license_plate"),
                model: r.get_opt_str("model"),
                is_active: r.get_bool("is_active"),
                assigned_driver: driver,
                has_route_today: status_map.contains_key(&tid),
                route_status_today: status_map.get(&tid).copied(),
            }
        })
        .collect();
    Ok(Json(out))
}

async fn create_truck(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    JsonBody(payload): JsonBody<TruckCreate>,
) -> Result<(StatusCode, Json<TruckOut>), AppError> {
    payload.validate()?;
    let plate = payload.license_plate.trim().to_uppercase();
    if state
        .db
        .fetch_optional(
            "SELECT id FROM trucks WHERE company_id = $1 AND license_plate = $2",
            &[DbParam::Uuid(user.company_id), DbParam::Text(plate.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            format!("Ya existe un camión con placa {plate}."),
            "PLATE_EXISTS",
        ));
    }

    if let Some(did) = payload.assigned_driver_id {
        validate_driver(&state.db, user.company_id, did).await?;
    }

    let id = Uuid::new_v4();
    let now = utcnow();
    let model = payload
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    state
        .db
        .execute(
            "INSERT INTO trucks (
                id, company_id, license_plate, model, assigned_driver_id,
                is_active, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            &[
                DbParam::Uuid(id),
                DbParam::Uuid(user.company_id),
                DbParam::Text(plate),
                DbParam::OptText(model),
                DbParam::OptUuid(payload.assigned_driver_id),
                DbParam::Bool(true),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;

    let out = fetch_truck_out(&state.db, user.company_id, id, &state.settings.report_timezone)
        .await?
        .ok_or_else(|| AppError::internal("Error leyendo camión creado."))?;
    Ok((StatusCode::CREATED, Json(out)))
}

async fn update_truck(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    PathParam(truck_id): PathParam<Uuid>,
    JsonBody(payload): JsonBody<TruckUpdate>,
) -> Result<Json<TruckOut>, AppError> {
    payload.validate()?;
    let row = state
        .db
        .fetch_optional(
            "SELECT id, license_plate, model, assigned_driver_id, is_active
             FROM trucks WHERE id = $1 AND company_id = $2",
            &[DbParam::Uuid(truck_id), DbParam::Uuid(user.company_id)],
        )
        .await?;
    let Some(row) = row else {
        return Err(AppError::not_found(
            "Camión no encontrado.",
            "TRUCK_NOT_FOUND",
        ));
    };

    let mut plate = row.get_str("license_plate");
    let mut model = row.get_opt_str("model");
    let mut driver_id = row.get_opt_uuid("assigned_driver_id");
    let mut is_active = row.get_bool("is_active");

    if let Some(new_plate) = payload.license_plate.as_deref().filter(|s| !s.trim().is_empty()) {
        let p = new_plate.trim().to_uppercase();
        if state
            .db
            .fetch_optional(
                "SELECT id FROM trucks WHERE company_id = $1 AND license_plate = $2 AND id <> $3",
                &[
                    DbParam::Uuid(user.company_id),
                    DbParam::Text(p.clone()),
                    DbParam::Uuid(truck_id),
                ],
            )
            .await?
            .is_some()
        {
            return Err(AppError::conflict(
                format!("Ya existe un camión con placa {p}."),
                "PLATE_EXISTS",
            ));
        }
        plate = p;
    }

    match payload.model {
        PatchField::Missing => {}
        PatchField::Null => model = None,
        PatchField::Value(m) => {
            let t = m.trim();
            model = if t.is_empty() { None } else { Some(t.to_string()) };
        }
    }

    match payload.assigned_driver_id {
        PatchField::Missing => {}
        PatchField::Null => driver_id = None,
        PatchField::Value(did) => {
            validate_driver(&state.db, user.company_id, did).await?;
            driver_id = Some(did);
        }
    }

    if let Some(active) = payload.is_active {
        is_active = active;
    }

    state
        .db
        .execute(
            "UPDATE trucks
             SET license_plate = $1, model = $2, assigned_driver_id = $3,
                 is_active = $4, updated_at = $5
             WHERE id = $6",
            &[
                DbParam::Text(plate),
                DbParam::OptText(model),
                DbParam::OptUuid(driver_id),
                DbParam::Bool(is_active),
                DbParam::DateTime(utcnow()),
                DbParam::Uuid(truck_id),
            ],
        )
        .await?;

    let out = fetch_truck_out(
        &state.db,
        user.company_id,
        truck_id,
        &state.settings.report_timezone,
    )
    .await?
    .ok_or_else(|| AppError::internal("Error leyendo camión actualizado."))?;
    Ok(Json(out))
}

async fn deactivate_truck(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    PathParam(truck_id): PathParam<Uuid>,
) -> Result<Json<Message>, AppError> {
    let row = state
        .db
        .fetch_optional(
            "SELECT license_plate FROM trucks WHERE id = $1 AND company_id = $2",
            &[DbParam::Uuid(truck_id), DbParam::Uuid(user.company_id)],
        )
        .await?;
    let Some(row) = row else {
        return Err(AppError::not_found(
            "Camión no encontrado.",
            "TRUCK_NOT_FOUND",
        ));
    };
    let plate = row.get_str("license_plate");

    state
        .db
        .execute(
            "UPDATE trucks SET is_active = $1, updated_at = $2 WHERE id = $3",
            &[
                DbParam::Bool(false),
                DbParam::DateTime(utcnow()),
                DbParam::Uuid(truck_id),
            ],
        )
        .await?;

    Ok(Json(Message::ok(format!("Camión {plate} desactivado."))))
}

async fn download_template(_staff: ActiveStaffUser) -> Response {
    let mut resp = (StatusCode::OK, imports::TRUCKS_CSV_TEMPLATE).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"rutiva_camiones_plantilla.csv\""),
    );
    resp
}

async fn import_trucks(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    mut multipart: Multipart,
) -> Result<Json<ImportResult>, AppError> {
    let mut filename = "trucks.csv".to_string();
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

    let bytes = content.ok_or_else(|| AppError::validation("file", "Campo file requerido"))?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err(AppError::payload_too_large(
            "Archivo mayor a 8 MB.",
            "FILE_TOO_LARGE",
        ));
    }

    let parsed = imports::parse_trucks_file(&filename, &bytes).map_err(|e| match e {
        ImportErr::Parse(m) => AppError::unprocessable(m, "IMPORT_PARSE_ERROR"),
        ImportErr::Row(m) => AppError::unprocessable(m, "IMPORT_ROW_ERROR"),
    })?;

    let total_rows = parsed.rows.len() + parsed.errors.len();
    if parsed.rows.is_empty() {
        let msg = parsed
            .errors
            .first()
            .cloned()
            .unwrap_or_else(|| "El archivo no contiene filas válidas.".to_string());
        return Err(AppError::unprocessable(msg, "IMPORT_EMPTY"));
    }

    let mut tx = state.db.begin().await?;
    let driver_rows = tx
        .fetch_all(
            "SELECT id, user_cedula FROM users
             WHERE company_id = $1 AND role = 'DRIVER' AND is_active = $2",
            &[DbParam::Uuid(user.company_id), DbParam::Bool(true)],
        )
        .await?;
    let drivers: HashMap<String, Uuid> = driver_rows
        .into_iter()
        .map(|r| (r.get_str("user_cedula"), r.get_uuid("id")))
        .collect();

    let truck_rows = tx
        .fetch_all(
            "SELECT id, license_plate, model, assigned_driver_id
             FROM trucks WHERE company_id = $1",
            &[DbParam::Uuid(user.company_id)],
        )
        .await?;
    let mut existing: HashMap<String, (Uuid, Option<String>, Option<Uuid>)> = truck_rows
        .into_iter()
        .map(|r| {
            (
                r.get_str("license_plate"),
                (
                    r.get_uuid("id"),
                    r.get_opt_str("model"),
                    r.get_opt_uuid("assigned_driver_id"),
                ),
            )
        })
        .collect();

    let mut errors = parsed.errors;
    let mut created = 0usize;
    let mut updated = 0usize;
    let now = utcnow();

    for row in &parsed.rows {
        let resolved_driver = match &row.driver_cedula {
            Some(ced) => match drivers.get(ced) {
                Some(&did) => Some(did),
                None => {
                    errors.push(format!(
                        "Fila {}: conductor con cédula {} no encontrado o inactivo.",
                        row.row_number, ced
                    ));
                    continue;
                }
            },
            None => None,
        };

        if let Some((tid, cur_model, cur_driver)) = existing.get(&row.license_plate).cloned() {
            let next_model = row.model.clone().or(cur_model);
            let next_driver = resolved_driver.or(cur_driver);
            tx.execute(
                "UPDATE trucks
                 SET model = $1, assigned_driver_id = $2, is_active = $3, updated_at = $4
                 WHERE id = $5",
                &[
                    DbParam::OptText(next_model.clone()),
                    DbParam::OptUuid(next_driver),
                    DbParam::Bool(true),
                    DbParam::DateTime(now),
                    DbParam::Uuid(tid),
                ],
            )
            .await?;
            existing.insert(row.license_plate.clone(), (tid, next_model, next_driver));
            updated += 1;
        } else {
            let tid = Uuid::new_v4();
            tx.execute(
                "INSERT INTO trucks (
                    id, company_id, license_plate, model, assigned_driver_id,
                    is_active, created_at, updated_at
                ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                &[
                    DbParam::Uuid(tid),
                    DbParam::Uuid(user.company_id),
                    DbParam::Text(row.license_plate.clone()),
                    DbParam::OptText(row.model.clone()),
                    DbParam::OptUuid(resolved_driver),
                    DbParam::Bool(true),
                    DbParam::DateTime(now),
                    DbParam::DateTime(now),
                ],
            )
            .await?;
            existing.insert(
                row.license_plate.clone(),
                (tid, row.model.clone(), resolved_driver),
            );
            created += 1;
        }
    }
    tx.commit().await?;

    Ok(Json(ImportResult {
        total_rows,
        created,
        updated,
        errors,
    }))
}
