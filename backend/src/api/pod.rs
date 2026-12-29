//! Public PoD image serving by unguessable UUID (/api/v1/pod/{file_id}).

use axum::{
    Router,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use uuid::Uuid;

use crate::AppState;
use crate::db::DbParam;
use crate::error::{AppError, PathParam};

pub fn router() -> Router<AppState> {
    Router::new().route("/{file_id}", get(get_pod_file))
}

async fn get_pod_file(
    State(state): State<AppState>,
    PathParam(file_id): PathParam<Uuid>,
) -> Result<Response, AppError> {
    let row = state
        .db
        .fetch_optional(
            "SELECT company_id, content_type, sha256, data FROM pod_files WHERE id = $1",
            &[DbParam::Uuid(file_id)],
        )
        .await?;
    let Some(row) = row else {
        return Err(AppError::not_found(
            "Evidencia no encontrada.",
            "POD_NOT_FOUND",
        ));
    };

    let company_id = row.get_uuid("company_id");
    let content_type = row.get_str("content_type");
    let sha256 = row.get_str("sha256");
    let stored = row.get_bytes("data");
    let data = crate::core::crypto::decrypt_bytes(&state.settings, company_id, "pod", &stored)
        .map_err(|_| AppError::internal("No se pudo descifrar la evidencia de entrega."))?;

    let mut resp = (StatusCode::OK, data).into_response();
    if let Ok(ct) = HeaderValue::from_str(&content_type) {
        resp.headers_mut().insert(header::CONTENT_TYPE, ct);
    }
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    if let Ok(etag) = HeaderValue::from_str(&sha256) {
        resp.headers_mut().insert(header::ETAG, etag);
    }
    Ok(resp)
}
