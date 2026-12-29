//! Mobile endpoints (/api/v1/mobile/*): heartbeat, today manifest, live scan, sync-batch, PoD.

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, State},
    routing::{get, post},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::MobileContext;
use crate::core::geo::utcnow;
use crate::core::security::create_grace_token;
use crate::db::{DbParam, is_unique_violation};
use crate::error::{AppError, JsonBody};
use crate::models::Role;
use crate::schemas::Message;
use crate::schemas::auth::HeartbeatResponse;
use crate::schemas::mobile::{
    PodAttachRequest, PodUploadResponse, ScanRequest, ScanResponse, SyncBatchRequest,
    SyncBatchResponse,
};
use crate::services::audit::persist_security_events_tx;
use crate::services::licensing;
use crate::services::manifest::build_today_manifest;
use crate::services::pod::{evidence_url_is_valid_pool, prepare_pod};
use crate::services::scans::{ProcessScanErr, process_scan_batch, process_scan_tx};

pub fn router(max_upload_mb: usize) -> Router<AppState> {
    let pod_limit = max_upload_mb.saturating_add(2).saturating_mul(1024 * 1024);
    Router::new()
        .route("/heartbeat", post(heartbeat))
        .route("/routes/today", get(today_route))
        .route("/deliveries/scan", post(scan))
        .route("/deliveries/sync-batch", post(sync_batch))
        .route("/pod", post(upload_pod).layer(DefaultBodyLimit::max(pod_limit)))
        .route("/deliveries/pod-attach", post(attach_pod))
}

fn ensure_field_role(ctx: &MobileContext) -> Result<(), AppError> {
    if !matches!(ctx.user.role, Role::Driver | Role::Warehouse) {
        return Err(AppError::forbidden(
            "La app móvil es exclusiva para conductores y bodega.",
            "FORBIDDEN_ROLE",
        ));
    }
    Ok(())
}

async fn heartbeat(
    State(state): State<AppState>,
    ctx: MobileContext,
) -> Result<Json<HeartbeatResponse>, AppError> {
    let (grace_token, grace_expires_at) = create_grace_token(
        &state.settings,
        ctx.company.id,
        &ctx.company.license_key,
        &ctx.company.name,
        ctx.company.max_trucks,
    )
    .map_err(|_| AppError::internal("Error generando grace token."))?;

    let license = licensing::license_snapshot(&state.db, &state.settings, &ctx.company).await?;
    Ok(Json(HeartbeatResponse {
        server_time_utc: utcnow(),
        license,
        grace_token,
        grace_expires_at,
    }))
}

async fn today_route(
    State(state): State<AppState>,
    ctx: MobileContext,
) -> Result<Json<Value>, AppError> {
    let data = build_today_manifest(
        &state.db,
        &state.settings,
        ctx.company.id,
        &ctx.user,
        &state.settings.report_timezone,
        None,
    )
    .await?;
    Ok(Json(data))
}

async fn scan(
    State(state): State<AppState>,
    ctx: MobileContext,
    JsonBody(payload): JsonBody<ScanRequest>,
) -> Result<Json<ScanResponse>, AppError> {
    ensure_field_role(&ctx)?;
    payload.validate()?;

    let mut tx = state.db.begin().await?;
    tx.savepoint("sp_live_scan").await?;

    let res = process_scan_tx(
        &mut tx,
        &state.settings,
        &ctx.company,
        &ctx.user,
        &ctx.device_uuid,
        &payload,
        false,
        None,
    )
    .await;

    match res {
        Ok(outcome) => {
            tx.release_savepoint("sp_live_scan").await?;
            persist_security_events_tx(&mut tx, ctx.company.id, &outcome.security_events).await?;
            tx.commit().await?;

            let flags = if outcome.flags.is_empty() {
                None
            } else {
                Some(Value::Object(outcome.flags))
            };
            Ok(Json(ScanResponse {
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
                flags,
            }))
        }
        Err(ProcessScanErr::Business(se)) => {
            tx.rollback_to_savepoint("sp_live_scan").await?;
            persist_security_events_tx(&mut tx, ctx.company.id, &se.security_events).await?;
            tx.commit().await?;
            Err(se.into_app_error())
        }
        Err(ProcessScanErr::Db(db_err)) if is_unique_violation(&db_err) => {
            let _ = tx.rollback().await;
            Ok(Json(ScanResponse {
                accepted: true,
                duplicate: true,
                code: Some("ALREADY_SYNCED".to_string()),
                message: "Escaneo ya sincronizado previamente (idempotente).".to_string(),
                product_description: None,
                detail_status: None,
                route_completed: false,
                flags: None,
            }))
        }
        Err(ProcessScanErr::Db(db_err)) => {
            let _ = tx.rollback().await;
            Err(AppError::from(db_err))
        }
    }
}

async fn sync_batch(
    State(state): State<AppState>,
    ctx: MobileContext,
    JsonBody(payload): JsonBody<SyncBatchRequest>,
) -> Result<Json<SyncBatchResponse>, AppError> {
    ensure_field_role(&ctx)?;
    payload.validate()?;

    let (batch, results) = process_scan_batch(
        &state.db,
        &state.settings,
        &ctx.company,
        &ctx.user,
        &ctx.device_uuid,
        &payload.items,
    )
    .await?;

    Ok(Json(SyncBatchResponse {
        batch_id: batch.id,
        received: batch.received_count,
        accepted: batch.accepted_count,
        rejected: batch.rejected_count,
        duplicates: batch.duplicate_count,
        results,
    }))
}

async fn upload_pod(
    State(state): State<AppState>,
    ctx: MobileContext,
    mut multipart: Multipart,
) -> Result<Json<PodUploadResponse>, AppError> {
    let mut kind: Option<String> = None;
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut content_type: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| AppError::validation("multipart", "Error leyendo formulario multipart"))?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "kind" {
            let text = field
                .text()
                .await
                .map_err(|_| AppError::validation("kind", "Campo kind inválido"))?;
            kind = Some(text.trim().to_string());
        } else if name == "file" {
            content_type = field.content_type().map(|s| s.to_string());
            let bytes = field
                .bytes()
                .await
                .map_err(|_| AppError::validation("file", "No se pudo leer el archivo"))?;
            file_bytes = Some(bytes.to_vec());
        }
    }

    let kind = kind.ok_or_else(|| AppError::validation("kind", "Campo kind requerido"))?;
    if kind != "signature" && kind != "photo" {
        return Err(AppError::validation(
            "kind",
            "Debe ser 'signature' o 'photo'",
        ));
    }

    let data = file_bytes.ok_or_else(|| AppError::validation("file", "Campo file requerido"))?;
    let max_bytes = state.settings.max_upload_mb * 1024 * 1024;
    if data.len() > max_bytes {
        return Err(AppError::payload_too_large(
            format!("Archivo excede {} MB.", state.settings.max_upload_mb),
            "FILE_TOO_LARGE",
        ));
    }
    if data.len() < 32 {
        return Err(AppError::unprocessable(
            "Archivo vacío o corrupto.",
            "EMPTY_FILE",
        ));
    }

    let ct_clean = content_type
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase()
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();

    if !matches!(
        ct_clean.as_str(),
        "image/png" | "image/jpeg" | "image/jpg" | "image/webp"
    ) {
        return Err(AppError::unsupported_media_type(
            format!(
                "Tipo no soportado: {}. Use PNG/JPEG/WEBP.",
                if ct_clean.is_empty() {
                    "desconocido"
                } else {
                    &ct_clean
                }
            ),
            "UNSUPPORTED_MEDIA_TYPE",
        ));
    }

    let kind_clone = kind.clone();
    let (stored, stored_type) = tokio::task::spawn_blocking(move || prepare_pod(&data, &kind_clone))
        .await
        .map_err(|_| AppError::internal("Error procesando imagen."))?
        .map_err(|e| AppError::unprocessable(e.0, "INVALID_POD_IMAGE"))?;

    let digest = hex::encode(Sha256::digest(&stored));
    let pod_id = Uuid::new_v4();
    let now = utcnow();
    let size_bytes = stored.len();
    let encrypted_bytes =
        crate::core::crypto::encrypt_bytes(&state.settings, ctx.company.id, "pod", &stored)
            .map_err(|_| AppError::internal("No se pudo cifrar la evidencia de entrega."))?;

    state
        .db
        .execute(
            "INSERT INTO pod_files (
                id, company_id, kind, content_type, size_bytes, sha256, data, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            &[
                DbParam::Uuid(pod_id),
                DbParam::Uuid(ctx.company.id),
                DbParam::Text(kind.clone()),
                DbParam::Text(stored_type.to_string()),
                DbParam::I32(size_bytes as i32),
                DbParam::Text(digest.clone()),
                DbParam::Bytes(encrypted_bytes),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;

    let url = format!("/api/v1/pod/{pod_id}");
    Ok(Json(PodUploadResponse {
        url,
        kind,
        size_bytes,
        sha256: digest,
    }))
}

async fn attach_pod(
    State(state): State<AppState>,
    ctx: MobileContext,
    JsonBody(payload): JsonBody<PodAttachRequest>,
) -> Result<Json<Message>, AppError> {
    ensure_field_role(&ctx)?;
    payload.validate()?;

    for (url_opt, kind) in [
        (&payload.pod_signature_url, "signature"),
        (&payload.pod_photo_url, "photo"),
    ] {
        if let Some(url) = url_opt.as_deref().filter(|s| !s.is_empty())
            && !evidence_url_is_valid_pool(&state.db, ctx.company.id, url, kind).await?
        {
            return Err(AppError::unprocessable(
                "URL de evidencia no válida.",
                "INVALID_POD_URL",
            ));
        }
    }

    let existing = state
        .db
        .fetch_optional(
            "SELECT id, pod_signature_url, pod_photo_url FROM delivery_logs
             WHERE scan_uuid = $1 AND company_id = $2",
            &[
                DbParam::Text(payload.scan_uuid.clone()),
                DbParam::Uuid(ctx.company.id),
            ],
        )
        .await?;

    let Some(row) = existing else {
        return Err(AppError::not_found(
            "Escaneo no encontrado para adjuntar evidencia.",
            "SCAN_NOT_FOUND",
        ));
    };

    let sig = payload
        .pod_signature_url
        .filter(|s| !s.is_empty())
        .or_else(|| row.get_opt_str("pod_signature_url"));
    let photo = payload
        .pod_photo_url
        .filter(|s| !s.is_empty())
        .or_else(|| row.get_opt_str("pod_photo_url"));

    state
        .db
        .execute(
            "UPDATE delivery_logs
             SET pod_signature_url = $1, pod_photo_url = $2, updated_at = $3
             WHERE id = $4",
            &[
                DbParam::OptText(sig),
                DbParam::OptText(photo),
                DbParam::DateTime(utcnow()),
                DbParam::Uuid(row.get_uuid("id")),
            ],
        )
        .await?;

    let _ = json!({}); // keep import parity if needed
    Ok(Json(Message::with_code(
        "Evidencia de entrega adjuntada.",
        "POD_ATTACHED",
    )))
}
