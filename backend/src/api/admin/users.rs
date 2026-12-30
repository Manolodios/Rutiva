//! Admin user management (/api/v1/admin/users/*).

use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::{ActiveAdminUser, ActiveStaffUser, user_from_row};
use crate::core::geo::utcnow;
use crate::core::security::hash_pin_async;
use crate::db::DbParam;
use crate::error::{AppError, JsonBody, PathParam};
use crate::models::{Role, User};
use crate::schemas::Message;
use crate::schemas::admin::{
    ImportResult, PinResetRequest, UserBrief, UserCreate, UserOut, UserUpdate,
};
use crate::services::imports::{self, ImportErr};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_users).post(create_user))
        .route("/drivers", get(list_drivers))
        .route("/template.csv", get(download_template))
        .route(
            "/import",
            post(import_users).layer(DefaultBodyLimit::max(10 * 1024 * 1024)),
        )
        .route("/{user_id}", patch(update_user))
        .route("/{user_id}/reset-pin", post(reset_pin))
}

fn user_out(u: &User) -> UserOut {
    UserOut {
        id: u.id,
        user_cedula: u.user_cedula.clone(),
        full_name: u.full_name.clone(),
        role: u.role,
        is_active: u.is_active,
        last_login_at: u.last_login_at,
        created_at: u.created_at,
    }
}

async fn get_tenant_user(
    state: &AppState,
    company_id: Uuid,
    user_id: Uuid,
) -> Result<User, AppError> {
    let row = state
        .db
        .fetch_optional(
            "SELECT id, company_id, user_cedula, pin_hash, full_name, role,
                    is_active, last_login_at, created_at, updated_at
             FROM users WHERE id = $1 AND company_id = $2",
            &[DbParam::Uuid(user_id), DbParam::Uuid(company_id)],
        )
        .await?;
    row.as_ref()
        .map(user_from_row)
        .ok_or_else(|| AppError::not_found("Usuario no encontrado.", "USER_NOT_FOUND"))
}

async fn list_users(
    State(state): State<AppState>,
    ActiveAdminUser { user, .. }: ActiveAdminUser,
) -> Result<Json<Vec<UserOut>>, AppError> {
    let rows = state
        .db
        .fetch_all(
            "SELECT id, company_id, user_cedula, pin_hash, full_name, role,
                    is_active, last_login_at, created_at, updated_at
             FROM users
             WHERE company_id = $1
             ORDER BY role, full_name",
            &[DbParam::Uuid(user.company_id)],
        )
        .await?;
    Ok(Json(rows.iter().map(|r| user_out(&user_from_row(r))).collect()))
}

async fn list_drivers(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
) -> Result<Json<Vec<UserBrief>>, AppError> {
    let rows = state
        .db
        .fetch_all(
            "SELECT id, user_cedula, full_name, role
             FROM users
             WHERE company_id = $1 AND role = 'DRIVER' AND is_active = $2
             ORDER BY full_name",
            &[DbParam::Uuid(user.company_id), DbParam::Bool(true)],
        )
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| UserBrief {
                id: r.get_uuid("id"),
                user_cedula: r.get_str("user_cedula"),
                full_name: r.get_str("full_name"),
                role: Role::from_db(&r.get_str("role")),
            })
            .collect(),
    ))
}

async fn create_user(
    State(state): State<AppState>,
    ActiveAdminUser { user, .. }: ActiveAdminUser,
    JsonBody(payload): JsonBody<UserCreate>,
) -> Result<(StatusCode, Json<UserOut>), AppError> {
    payload.validate()?;
    let cedula = payload.user_cedula.trim().to_string();
    if state
        .db
        .fetch_optional(
            "SELECT id FROM users WHERE user_cedula = $1",
            &[DbParam::Text(cedula.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            format!("La cédula {cedula} ya está registrada."),
            "CEDULA_EXISTS",
        ));
    }

    let id = Uuid::new_v4();
    let now = utcnow();
    let full_name = payload.full_name.trim().to_string();
    let pin_hash = hash_pin_async(payload.pin.clone())
        .await
        .map_err(|_| AppError::internal("Error encriptando PIN."))?;

    state
        .db
        .execute(
            "INSERT INTO users (
                id, company_id, user_cedula, pin_hash, full_name, role,
                is_active, last_login_at, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            &[
                DbParam::Uuid(id),
                DbParam::Uuid(user.company_id),
                DbParam::Text(cedula.clone()),
                DbParam::Text(pin_hash),
                DbParam::Text(full_name.clone()),
                DbParam::Text(payload.role.as_str().to_string()),
                DbParam::Bool(true),
                DbParam::OptDateTime(None),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(UserOut {
            id,
            user_cedula: cedula,
            full_name,
            role: payload.role,
            is_active: true,
            last_login_at: None,
            created_at: now,
        }),
    ))
}

async fn update_user(
    State(state): State<AppState>,
    ActiveAdminUser { user, .. }: ActiveAdminUser,
    PathParam(user_id): PathParam<Uuid>,
    JsonBody(payload): JsonBody<UserUpdate>,
) -> Result<Json<UserOut>, AppError> {
    payload.validate()?;
    let mut target = get_tenant_user(&state, user.company_id, user_id).await?;

    if payload.is_active == Some(false) && target.id == user.id {
        return Err(AppError::unprocessable(
            "No puede desactivar su propio usuario.",
            "CANNOT_DISABLE_SELF",
        ));
    }

    if let Some(name) = payload.full_name.as_deref().filter(|s| !s.trim().is_empty()) {
        target.full_name = name.trim().to_string();
    }
    if let Some(role) = payload.role {
        if target.id == user.id && role != user.role {
            return Err(AppError::unprocessable(
                "No puede cambiar su propio rol.",
                "CANNOT_CHANGE_OWN_ROLE",
            ));
        }
        target.role = role;
    }
    if let Some(active) = payload.is_active {
        target.is_active = active;
    }

    state
        .db
        .execute(
            "UPDATE users
             SET full_name = $1, role = $2, is_active = $3, updated_at = $4
             WHERE id = $5",
            &[
                DbParam::Text(target.full_name.clone()),
                DbParam::Text(target.role.as_str().to_string()),
                DbParam::Bool(target.is_active),
                DbParam::DateTime(utcnow()),
                DbParam::Uuid(target.id),
            ],
        )
        .await?;

    Ok(Json(user_out(&target)))
}

async fn reset_pin(
    State(state): State<AppState>,
    ActiveAdminUser { user, .. }: ActiveAdminUser,
    PathParam(user_id): PathParam<Uuid>,
    JsonBody(payload): JsonBody<PinResetRequest>,
) -> Result<Json<Message>, AppError> {
    payload.validate()?;
    let target = get_tenant_user(&state, user.company_id, user_id).await?;
    let pin_hash = hash_pin_async(payload.pin.clone())
        .await
        .map_err(|_| AppError::internal("Error encriptando PIN."))?;

    state
        .db
        .execute(
            "UPDATE users SET pin_hash = $1, updated_at = $2 WHERE id = $3",
            &[
                DbParam::Text(pin_hash),
                DbParam::DateTime(utcnow()),
                DbParam::Uuid(target.id),
            ],
        )
        .await?;

    Ok(Json(Message::ok(format!(
        "PIN restablecido para {}.",
        target.full_name
    ))))
}

async fn download_template(_admin: ActiveAdminUser) -> Response {
    let mut resp = (StatusCode::OK, imports::USERS_CSV_TEMPLATE).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"rutiva_usuarios_plantilla.csv\""),
    );
    resp
}

async fn import_users(
    State(state): State<AppState>,
    ActiveAdminUser { user, .. }: ActiveAdminUser,
    mut multipart: Multipart,
) -> Result<Json<ImportResult>, AppError> {
    let mut filename = "users.csv".to_string();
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

    let parsed = imports::parse_users_file(&filename, &bytes).map_err(|e| match e {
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

    // Pre-hash provided PINs outside the DB transaction to avoid holding write locks.
    let mut hashed_pins: Vec<Option<String>> = Vec::with_capacity(parsed.rows.len());
    for row in &parsed.rows {
        if let Some(pin) = &row.pin {
            let h = hash_pin_async(pin.clone())
                .await
                .map_err(|_| AppError::internal("Error encriptando PIN."))?;
            hashed_pins.push(Some(h));
        } else {
            hashed_pins.push(None);
        }
    }

    let mut tx = state.db.begin().await?;
    let mut known: HashMap<String, (Uuid, Uuid)> = HashMap::new();
    let mut errors = parsed.errors;
    let mut created = 0usize;
    let mut updated = 0usize;
    let now = utcnow();

    for (row, pin_hash) in parsed.rows.iter().zip(hashed_pins.into_iter()) {
        let existing = if let Some(&pair) = known.get(&row.user_cedula) {
            Some(pair)
        } else {
            let db_row = tx
                .fetch_optional(
                    "SELECT id, company_id FROM users WHERE user_cedula = $1",
                    &[DbParam::Text(row.user_cedula.clone())],
                )
                .await?;
            db_row.map(|r| {
                let pair = (r.get_uuid("id"), r.get_uuid("company_id"));
                known.insert(row.user_cedula.clone(), pair);
                pair
            })
        };

        if let Some((uid, cid)) = existing {
            if cid != user.company_id {
                errors.push(format!(
                    "Fila {}: la cédula {} ya está registrada en otra empresa.",
                    row.row_number, row.user_cedula
                ));
                continue;
            }
            if uid == user.id && row.role != user.role {
                errors.push(format!(
                    "Fila {}: no puede cambiar su propio rol.",
                    row.row_number
                ));
                continue;
            }
            if let Some(ph) = pin_hash {
                tx.execute(
                    "UPDATE users
                     SET full_name = $1, role = $2, pin_hash = $3, is_active = $4, updated_at = $5
                     WHERE id = $6",
                    &[
                        DbParam::Text(row.full_name.clone()),
                        DbParam::Text(row.role.as_str().to_string()),
                        DbParam::Text(ph),
                        DbParam::Bool(true),
                        DbParam::DateTime(now),
                        DbParam::Uuid(uid),
                    ],
                )
                .await?;
            } else {
                tx.execute(
                    "UPDATE users
                     SET full_name = $1, role = $2, is_active = $3, updated_at = $4
                     WHERE id = $5",
                    &[
                        DbParam::Text(row.full_name.clone()),
                        DbParam::Text(row.role.as_str().to_string()),
                        DbParam::Bool(true),
                        DbParam::DateTime(now),
                        DbParam::Uuid(uid),
                    ],
                )
                .await?;
            }
            updated += 1;
        } else {
            let Some(ph) = pin_hash else {
                errors.push(format!(
                    "Fila {}: pin de 4 dígitos requerido para crear el usuario {}.",
                    row.row_number, row.user_cedula
                ));
                continue;
            };
            let uid = Uuid::new_v4();
            tx.execute(
                "INSERT INTO users (
                    id, company_id, user_cedula, pin_hash, full_name, role,
                    is_active, last_login_at, created_at, updated_at
                ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                &[
                    DbParam::Uuid(uid),
                    DbParam::Uuid(user.company_id),
                    DbParam::Text(row.user_cedula.clone()),
                    DbParam::Text(ph),
                    DbParam::Text(row.full_name.clone()),
                    DbParam::Text(row.role.as_str().to_string()),
                    DbParam::Bool(true),
                    DbParam::OptDateTime(None),
                    DbParam::DateTime(now),
                    DbParam::DateTime(now),
                ],
            )
            .await?;
            known.insert(row.user_cedula.clone(), (uid, user.company_id));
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
