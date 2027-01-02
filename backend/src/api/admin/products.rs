//! Admin products catalog: CRUD, CSV/Excel bulk import, QR PNG and QR sticker PDF.

use std::collections::HashMap;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use serde::Deserialize;
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::ActiveStaffUser;
use crate::core::geo::utcnow;
use crate::db::{DbParam, DbPool, DbRow, in_placeholders};
use crate::error::{AppError, JsonBody, PathParam, QueryParams};
use crate::schemas::admin::{
    ImportResult, PatchField, ProductCreate, ProductOut, ProductUpdate, normalize_handling_tag,
};
use crate::services::imports::{self, ImportErr};
use crate::services::qrpdf::{QrLabelItem, generate_qr_label_sheet, qr_png_bytes};

const MAX_LABELS_PER_SHEET: usize = 480;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_products).post(create_product))
        .route("/template.csv", get(download_template))
        .route(
            "/import",
            post(import_products).layer(DefaultBodyLimit::max(12 * 1024 * 1024)),
        )
        .route("/qr-sheet.pdf", get(qr_sheet))
        .route("/{product_id}", patch(update_product))
        .route("/{product_id}/qr.png", get(product_qr_png))
}

fn product_out(r: &DbRow) -> ProductOut {
    ProductOut {
        id: r.get_uuid("id"),
        barcode_qr: r.get_str("barcode_qr"),
        description: r.get_str("description"),
        unit: r.get_str("unit"),
        weight: r.get_f64("weight"),
        handling_tag: r.get_opt_str("handling_tag"),
        is_active: r.get_bool("is_active"),
        created_at: r.get_datetime("created_at"),
    }
}

async fn get_tenant_product(
    db: &DbPool,
    company_id: Uuid,
    product_id: Uuid,
) -> Result<ProductOut, AppError> {
    let row = db
        .fetch_optional(
            "SELECT id, barcode_qr, description, unit, weight, handling_tag, is_active, created_at
             FROM products WHERE id = $1 AND company_id = $2",
            &[DbParam::Uuid(product_id), DbParam::Uuid(company_id)],
        )
        .await?;
    row.as_ref()
        .map(product_out)
        .ok_or_else(|| AppError::not_found("Producto no encontrado.", "PRODUCT_NOT_FOUND"))
}

#[derive(Debug, Deserialize)]
struct ListProductsQuery {
    q: Option<String>,
    include_inactive: Option<bool>,
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn list_products(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    QueryParams(q): QueryParams<ListProductsQuery>,
) -> Result<Json<Vec<ProductOut>>, AppError> {
    if let Some(search) = &q.q
        && search.chars().count() > 100
    {
        return Err(AppError::validation("q", "Máximo 100 caracteres"));
    }
    let limit = q.limit.unwrap_or(200);
    let offset = q.offset.unwrap_or(0);
    if !(1..=2000).contains(&limit) {
        return Err(AppError::validation("limit", "Debe estar entre 1 y 2000"));
    }
    if offset < 0 {
        return Err(AppError::validation("offset", "Debe ser >= 0"));
    }

    let include_inactive = q.include_inactive.unwrap_or(false);
    let mut sql = String::from(
        "SELECT id, barcode_qr, description, unit, weight, handling_tag, is_active, created_at
         FROM products WHERE company_id = $1",
    );
    let mut params = vec![DbParam::Uuid(user.company_id)];

    if !include_inactive {
        let idx = params.len() + 1;
        sql.push_str(&format!(" AND is_active = ${idx}"));
        params.push(DbParam::Bool(true));
    }

    if let Some(search) = q.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let idx = params.len() + 1;
        sql.push_str(&format!(
            " AND (LOWER(barcode_qr) LIKE LOWER(${idx}) OR LOWER(description) LIKE LOWER(${idx}))"
        ));
        params.push(DbParam::Text(format!("%{search}%")));
    }

    let lim_idx = params.len() + 1;
    let off_idx = params.len() + 2;
    sql.push_str(&format!(
        " ORDER BY description, id LIMIT ${lim_idx} OFFSET ${off_idx}"
    ));
    params.push(DbParam::I64(limit));
    params.push(DbParam::I64(offset));

    let rows = state.db.fetch_all(&sql, &params).await?;
    Ok(Json(rows.iter().map(product_out).collect()))
}

async fn create_product(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    JsonBody(payload): JsonBody<ProductCreate>,
) -> Result<(StatusCode, Json<ProductOut>), AppError> {
    payload.validate()?;
    let barcode = payload.barcode_qr.trim().to_string();

    if state
        .db
        .fetch_optional(
            "SELECT id FROM products WHERE company_id = $1 AND barcode_qr = $2",
            &[DbParam::Uuid(user.company_id), DbParam::Text(barcode.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            format!("El código {barcode} ya existe."),
            "BARCODE_EXISTS",
        ));
    }

    let id = Uuid::new_v4();
    let now = utcnow();
    let desc = payload.description.trim().to_string();
    let unit_raw = payload.unit.trim();
    let unit: String = (if unit_raw.is_empty() { "UNIT" } else { unit_raw })
        .to_uppercase()
        .chars()
        .take(20)
        .collect();

    let handling_tag = normalize_handling_tag(payload.handling_tag.as_deref())?;

    state
        .db
        .execute(
            "INSERT INTO products (
                id, company_id, barcode_qr, description, unit, weight, handling_tag,
                is_active, created_at, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            &[
                DbParam::Uuid(id),
                DbParam::Uuid(user.company_id),
                DbParam::Text(barcode.clone()),
                DbParam::Text(desc.clone()),
                DbParam::Text(unit.clone()),
                DbParam::Decimal(payload.weight),
                DbParam::OptText(handling_tag.clone()),
                DbParam::Bool(true),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(ProductOut {
            id,
            barcode_qr: barcode,
            description: desc,
            unit,
            weight: payload.weight,
            handling_tag,
            is_active: true,
            created_at: now,
        }),
    ))
}

async fn update_product(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    PathParam(product_id): PathParam<Uuid>,
    JsonBody(payload): JsonBody<ProductUpdate>,
) -> Result<Json<ProductOut>, AppError> {
    payload.validate()?;
    let mut prod = get_tenant_product(&state.db, user.company_id, product_id).await?;

    if let Some(bc) = payload.barcode_qr.as_deref().filter(|s| !s.trim().is_empty()) {
        let barcode = bc.trim().to_string();
        if state
            .db
            .fetch_optional(
                "SELECT id FROM products WHERE company_id = $1 AND barcode_qr = $2 AND id <> $3",
                &[
                    DbParam::Uuid(user.company_id),
                    DbParam::Text(barcode.clone()),
                    DbParam::Uuid(product_id),
                ],
            )
            .await?
            .is_some()
        {
            return Err(AppError::conflict(
                format!("El código {barcode} ya existe."),
                "BARCODE_EXISTS",
            ));
        }
        prod.barcode_qr = barcode;
    }

    if let Some(d) = payload.description.as_deref().filter(|s| !s.trim().is_empty()) {
        prod.description = d.trim().to_string();
    }
    if let Some(u) = payload.unit.as_deref().filter(|s| !s.trim().is_empty()) {
        prod.unit = u.trim().to_uppercase().chars().take(20).collect();
    }
    if let Some(w) = payload.weight {
        prod.weight = w;
    }
    match &payload.handling_tag {
        PatchField::Missing => {}
        PatchField::Null => prod.handling_tag = None,
        PatchField::Value(tag) => {
            prod.handling_tag = normalize_handling_tag(Some(tag.as_str()))?;
        }
    }
    if let Some(active) = payload.is_active {
        prod.is_active = active;
    }

    state
        .db
        .execute(
            "UPDATE products
             SET barcode_qr = $1, description = $2, unit = $3, weight = $4,
                 handling_tag = $5, is_active = $6, updated_at = $7
             WHERE id = $8",
            &[
                DbParam::Text(prod.barcode_qr.clone()),
                DbParam::Text(prod.description.clone()),
                DbParam::Text(prod.unit.clone()),
                DbParam::Decimal(prod.weight),
                DbParam::OptText(prod.handling_tag.clone()),
                DbParam::Bool(prod.is_active),
                DbParam::DateTime(utcnow()),
                DbParam::Uuid(product_id),
            ],
        )
        .await?;

    Ok(Json(prod))
}

async fn download_template(_staff: ActiveStaffUser) -> Response {
    let mut resp = (StatusCode::OK, imports::CSV_TEMPLATE).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"rutiva_productos_plantilla.csv\""),
    );
    resp
}

async fn import_products(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    mut multipart: Multipart,
) -> Result<Json<ImportResult>, AppError> {
    let mut filename = "products.csv".to_string();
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

    let rows = imports::parse_products_file(&filename, &bytes).map_err(|e| match e {
        ImportErr::Parse(m) => AppError::unprocessable(m, "IMPORT_PARSE_ERROR"),
        ImportErr::Row(m) => AppError::unprocessable(m, "IMPORT_ROW_ERROR"),
    })?;

    if rows.is_empty() {
        return Err(AppError::unprocessable(
            "El archivo no contiene filas válidas.",
            "IMPORT_EMPTY",
        ));
    }

    let mut tx = state.db.begin().await?;
    let existing_rows = tx
        .fetch_all(
            "SELECT id, barcode_qr FROM products WHERE company_id = $1",
            &[DbParam::Uuid(user.company_id)],
        )
        .await?;
    let mut existing: HashMap<String, Uuid> = existing_rows
        .into_iter()
        .map(|r| (r.get_str("barcode_qr"), r.get_uuid("id")))
        .collect();

    let mut created = 0usize;
    let mut updated = 0usize;
    let now = utcnow();

    for row in &rows {
        if let Some(&pid) = existing.get(&row.barcode_qr) {
            tx.execute(
                "UPDATE products
                 SET description = $1, unit = $2, weight = $3, is_active = $4, updated_at = $5
                 WHERE id = $6",
                &[
                    DbParam::Text(row.description.clone()),
                    DbParam::Text(row.unit.clone()),
                    DbParam::Decimal(row.weight),
                    DbParam::Bool(true),
                    DbParam::DateTime(now),
                    DbParam::Uuid(pid),
                ],
            )
            .await?;
            updated += 1;
        } else {
            let pid = Uuid::new_v4();
            tx.execute(
                "INSERT INTO products (
                    id, company_id, barcode_qr, description, unit, weight,
                    is_active, created_at, updated_at
                ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                &[
                    DbParam::Uuid(pid),
                    DbParam::Uuid(user.company_id),
                    DbParam::Text(row.barcode_qr.clone()),
                    DbParam::Text(row.description.clone()),
                    DbParam::Text(row.unit.clone()),
                    DbParam::Decimal(row.weight),
                    DbParam::Bool(true),
                    DbParam::DateTime(now),
                    DbParam::DateTime(now),
                ],
            )
            .await?;
            existing.insert(row.barcode_qr.clone(), pid);
            created += 1;
        }
    }
    tx.commit().await?;

    Ok(Json(ImportResult {
        total_rows: rows.len(),
        created,
        updated,
        errors: Vec::new(),
    }))
}

#[derive(Debug, Deserialize)]
struct QrSheetQuery {
    ids: Option<String>,
    copies: Option<usize>,
    batch_route_id: Option<Uuid>,
    batch_copies: Option<usize>,
}

async fn qr_sheet(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    QueryParams(q): QueryParams<QrSheetQuery>,
) -> Result<Response, AppError> {
    let copies = q.copies.unwrap_or(1);
    let batch_copies = q.batch_copies.unwrap_or(1);
    if !(1..=20).contains(&copies) {
        return Err(AppError::validation("copies", "Debe estar entre 1 y 20"));
    }
    if !(1..=100).contains(&batch_copies) {
        return Err(AppError::validation("batch_copies", "Debe estar entre 1 y 100"));
    }

    let mut sql = String::from(
        "SELECT id, barcode_qr, description, unit, weight, is_active, created_at
         FROM products WHERE company_id = $1 AND is_active = $2",
    );
    let mut params = vec![DbParam::Uuid(user.company_id), DbParam::Bool(true)];

    if let Some(ids_raw) = q.ids.as_deref().filter(|s| !s.trim().is_empty()) {
        let mut wanted = Vec::new();
        for part in ids_raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let id = Uuid::parse_str(part)
                .map_err(|_| AppError::unprocessable("Lista de ids inválida.", "INVALID_IDS"))?;
            wanted.push(id);
        }
        if !wanted.is_empty() {
            let ph = in_placeholders(params.len() + 1, wanted.len());
            sql.push_str(&format!(" AND id IN ({ph})"));
            for id in wanted {
                params.push(DbParam::Uuid(id));
            }
        }
    }
    sql.push_str(" ORDER BY description");

    let prod_rows = state.db.fetch_all(&sql, &params).await?;

    let mut labels = Vec::new();
    if let Some(route_id) = q.batch_route_id {
        let r = state
            .db
            .fetch_optional(
                "SELECT r.id, r.route_date, t.license_plate
                 FROM routes r
                 LEFT JOIN trucks t ON t.id = r.truck_id
                 WHERE r.id = $1 AND r.company_id = $2",
                &[DbParam::Uuid(route_id), DbParam::Uuid(user.company_id)],
            )
            .await?;
        let Some(r) = r else {
            return Err(AppError::not_found("Ruta no encontrada.", "ROUTE_NOT_FOUND"));
        };
        let plate = r
            .get_opt_str("license_plate")
            .unwrap_or_else(|| "—".to_string());
        let master = QrLabelItem {
            payload: format!("RUTA-BATCH:{}", r.get_uuid("id")),
            title: format!("MASTER RUTA {}", r.get_date("route_date").format("%Y-%m-%d")),
            subtitle: format!("Camion {plate}"),
            kind: "MASTER BATCH".to_string(),
        };
        for _ in 0..batch_copies {
            labels.push(master.clone());
        }
    }

    for pr in &prod_rows {
        let weight = pr.get_f64("weight");
        let w_str = if weight.fract() == 0.0 {
            format!("{}", weight as i64)
        } else {
            format!("{weight}")
        };
        let item = QrLabelItem {
            payload: pr.get_str("barcode_qr"),
            title: pr.get_str("description"),
            subtitle: format!("{} · {w_str} kg", pr.get_str("unit")),
            kind: "PRODUCT".to_string(),
        };
        for _ in 0..copies {
            labels.push(item.clone());
        }
    }

    if labels.is_empty() {
        return Err(AppError::unprocessable(
            "No hay productos para generar etiquetas.",
            "NO_LABELS",
        ));
    }
    if labels.len() > MAX_LABELS_PER_SHEET {
        return Err(AppError::unprocessable(
            format!(
                "Máximo {MAX_LABELS_PER_SHEET} etiquetas por PDF ({} solicitadas). Divida la selección.",
                labels.len()
            ),
            "TOO_MANY_LABELS",
        ));
    }

    let pdf = tokio::task::spawn_blocking(move || {
        generate_qr_label_sheet(&labels, "Rutiva - Etiquetas QR")
    })
    .await
    .map_err(|_| AppError::internal("Error generando PDF QR."))?;

    let mut resp = (StatusCode::OK, pdf).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"rutiva_etiquetas_qr.pdf\""),
    );
    Ok(resp)
}

#[derive(Debug, Deserialize)]
struct QrPngQuery {
    size: Option<u32>,
}

async fn product_qr_png(
    State(state): State<AppState>,
    ActiveStaffUser { user, .. }: ActiveStaffUser,
    PathParam(product_id): PathParam<Uuid>,
    QueryParams(q): QueryParams<QrPngQuery>,
) -> Result<Response, AppError> {
    let size = q.size.unwrap_or(8);
    if !(2..=20).contains(&size) {
        return Err(AppError::validation("size", "Debe estar entre 2 y 20"));
    }
    let prod = get_tenant_product(&state.db, user.company_id, product_id).await?;
    let barcode = prod.barcode_qr;
    let png = tokio::task::spawn_blocking(move || qr_png_bytes(&barcode, size, 1))
        .await
        .map_err(|_| AppError::internal("Error generando QR PNG."))?;

    let mut resp = (StatusCode::OK, png).into_response();
    resp.headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
    Ok(resp)
}
