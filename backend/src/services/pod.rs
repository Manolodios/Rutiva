//! Proof-of-delivery image normalization (PNG signatures, JPEG photos) & URL ownership check.

use std::io::Cursor;
use std::sync::LazyLock;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{ColorType, ImageDecoder, ImageEncoder};
use regex::Regex;
use uuid::Uuid;

use crate::db::{DbParam, DbPool, DbTx};

pub const MAX_STORED_BYTES: usize = 3 * 1024 * 1024;

static LEGACY_POD_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/uploads/pod/[A-Za-z0-9._-]+$").unwrap());

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct InvalidPodImage(pub String);

pub async fn evidence_url_is_valid_pool(
    db: &DbPool,
    company_id: Uuid,
    url: &str,
    kind: &str,
) -> Result<bool, sqlx::Error> {
    if let Some(rest) = url.strip_prefix("/api/v1/pod/") {
        let raw_id = rest.trim_matches('/');
        let Ok(file_id) = Uuid::parse_str(raw_id) else {
            return Ok(false);
        };
        let row = db
            .fetch_optional(
                "SELECT company_id, kind FROM pod_files WHERE id = $1",
                &[DbParam::Uuid(file_id)],
            )
            .await?;
        return Ok(match row {
            Some(r) => r.get_uuid("company_id") == company_id && r.get_str("kind") == kind,
            None => false,
        });
    }
    Ok(LEGACY_POD_PATH.is_match(url))
}

pub async fn evidence_url_is_valid_tx(
    tx: &mut DbTx<'_>,
    company_id: Uuid,
    url: &str,
    kind: &str,
) -> Result<bool, sqlx::Error> {
    if let Some(rest) = url.strip_prefix("/api/v1/pod/") {
        let raw_id = rest.trim_matches('/');
        let Ok(file_id) = Uuid::parse_str(raw_id) else {
            return Ok(false);
        };
        let row = tx
            .fetch_optional(
                "SELECT company_id, kind FROM pod_files WHERE id = $1",
                &[DbParam::Uuid(file_id)],
            )
            .await?;
        return Ok(match row {
            Some(r) => r.get_uuid("company_id") == company_id && r.get_str("kind") == kind,
            None => false,
        });
    }
    Ok(LEGACY_POD_PATH.is_match(url))
}

pub fn prepare_pod(data: &[u8], kind: &str) -> Result<(Vec<u8>, &'static str), InvalidPodImage> {
    let mut reader = image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|_| InvalidPodImage("Archivo de imagen no válido.".to_string()))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(10_000);
    limits.max_image_height = Some(10_000);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);

    let mut decoder = reader
        .into_decoder()
        .map_err(|_| InvalidPodImage("Archivo de imagen no válido.".to_string()))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(decoder)
        .map_err(|_| InvalidPodImage("Archivo de imagen no válido.".to_string()))?;
    img.apply_orientation(orientation);

    let (stored, content_type) = if kind == "signature" {
        let resized = if img.width() > 1000 || img.height() > 1000 {
            img.resize(1000, 1000, FilterType::Lanczos3)
        } else {
            img
        };
        let rgba = resized.to_rgba8();
        let mut buf = Vec::new();
        let encoder = PngEncoder::new(&mut buf);
        encoder
            .write_image(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
                ColorType::Rgba8.into(),
            )
            .map_err(|_| InvalidPodImage("Archivo de imagen no válido.".to_string()))?;
        (buf, "image/png")
    } else {
        let resized = if img.width() > 1600 || img.height() > 1600 {
            img.resize(1600, 1600, FilterType::Lanczos3)
        } else {
            img
        };
        let rgb = resized.to_rgb8();
        let mut buf = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(Cursor::new(&mut buf), 82);
        encoder
            .encode(rgb.as_raw(), rgb.width(), rgb.height(), ColorType::Rgb8.into())
            .map_err(|_| InvalidPodImage("Archivo de imagen no válido.".to_string()))?;
        (buf, "image/jpeg")
    };

    if stored.len() > MAX_STORED_BYTES {
        return Err(InvalidPodImage(
            "La imagen sigue siendo demasiado grande tras comprimirla.".to_string(),
        ));
    }

    Ok((stored, content_type))
}
