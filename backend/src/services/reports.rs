//! Delivery reporting: Excel (.xlsx via rust_xlsxwriter) and landscape A4 PDF.

use chrono::{Duration, NaiveDate};
use rust_xlsxwriter::{Color, Format, FormatAlign, Workbook};
use serde_json::Value;
use uuid::Uuid;

use crate::core::geo::{iso_utc, local_day_start_utc, parse_tz, utcnow};
use crate::db::{DbParam, DbPool};
use crate::services::pdf_writer::{A4_H, A4_W, MM, PdfDoc, PdfFont, PdfPage};

#[derive(Debug, Clone)]
pub struct DeliveryReportRow {
    pub date: String,
    pub route: String,
    pub truck: String,
    pub driver: String,
    pub barcode: String,
    pub product: String,
    pub qty: i32,
    pub action: String,
    pub detail_status: String,
    pub scan_utc: String,
    pub server_utc: String,
    pub scan_local: String,
    pub lat: f64,
    pub lon: f64,
    pub device: String,
    pub mock_gps: String,
    pub offline: String,
    pub flags: String,
    pub rejection: String,
    pub notes: String,
}

#[derive(Debug, Clone)]
pub struct RouteSummaryRow {
    pub date: String,
    pub truck: String,
    pub driver: String,
    pub status: String,
    pub lines: i64,
    pub assigned: i64,
    pub delivered: i64,
    pub completion_pct: f64,
}

/// Prevent Excel formula injection (`=`, `+`, `-`, `@`, `\t`, `\r`) on string cells.
pub fn sanitize_excel_cell(value: &str) -> String {
    if matches!(
        value.chars().next(),
        Some('=' | '+' | '-' | '@' | '\t' | '\r')
    ) {
        format!("'{value}")
    } else {
        value.to_string()
    }
}

pub async fn fetch_delivery_rows(
    db: &DbPool,
    settings: &crate::core::config::Settings,
    company_id: Uuid,
    date_from: NaiveDate,
    date_to: NaiveDate,
    route_id: Option<Uuid>,
    tz_name: &str,
) -> Result<Vec<DeliveryReportRow>, sqlx::Error> {
    let start = local_day_start_utc(Some(date_from), tz_name);
    let end = local_day_start_utc(Some(date_to + Duration::days(1)), tz_name);
    let tz = parse_tz(tz_name);

    let (sql, params) = if let Some(rid) = route_id {
        (
            "SELECT r.route_date, r.id AS route_id, t.license_plate, u.full_name AS driver_name,
                    p.barcode_qr, p.description AS product_desc, dl.quantity, dl.action,
                    rd.status AS detail_status, dl.scan_timestamp_utc, dl.server_timestamp_utc,
                    dl.latitude, dl.longitude, dl.device_uuid, dl.is_mocked_location,
                    dl.via_offline_batch, dl.flags, dl.rejection_reason, dl.rejection_notes
             FROM delivery_logs dl
             JOIN route_details rd ON rd.id = dl.route_detail_id
             JOIN products p ON p.id = rd.product_id
             JOIN routes r ON r.id = rd.route_id
             JOIN trucks t ON t.id = r.truck_id
             JOIN users u ON u.id = dl.driver_id
             WHERE dl.company_id = $1
               AND dl.server_timestamp_utc >= $2
               AND dl.server_timestamp_utc < $3
               AND r.id = $4
             ORDER BY dl.server_timestamp_utc ASC",
            vec![
                DbParam::Uuid(company_id),
                DbParam::DateTime(start),
                DbParam::DateTime(end),
                DbParam::Uuid(rid),
            ],
        )
    } else {
        (
            "SELECT r.route_date, r.id AS route_id, t.license_plate, u.full_name AS driver_name,
                    p.barcode_qr, p.description AS product_desc, dl.quantity, dl.action,
                    rd.status AS detail_status, dl.scan_timestamp_utc, dl.server_timestamp_utc,
                    dl.latitude, dl.longitude, dl.device_uuid, dl.is_mocked_location,
                    dl.via_offline_batch, dl.flags, dl.rejection_reason, dl.rejection_notes
             FROM delivery_logs dl
             JOIN route_details rd ON rd.id = dl.route_detail_id
             JOIN products p ON p.id = rd.product_id
             JOIN routes r ON r.id = rd.route_id
             JOIN trucks t ON t.id = r.truck_id
             JOIN users u ON u.id = dl.driver_id
             WHERE dl.company_id = $1
               AND dl.server_timestamp_utc >= $2
               AND dl.server_timestamp_utc < $3
             ORDER BY dl.server_timestamp_utc ASC",
            vec![
                DbParam::Uuid(company_id),
                DbParam::DateTime(start),
                DbParam::DateTime(end),
            ],
        )
    };

    let rows = db.fetch_all(sql, &params).await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let scan_ts = r.get_datetime("scan_timestamp_utc");
            let server_ts = r.get_datetime("server_timestamp_utc");
            let local_ts = scan_ts.with_timezone(&tz);
            let flags_str = match r.get_json("flags") {
                Some(Value::Object(map)) => map
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => String::new(),
            };
            let rid = r.get_uuid("route_id").to_string();
            let dev = r.get_str("device_uuid");
            DeliveryReportRow {
                date: r.get_date("route_date").format("%Y-%m-%d").to_string(),
                route: rid.chars().take(8).collect(),
                truck: r.get_str("license_plate"),
                driver: r.get_str("driver_name"),
                barcode: r.get_str("barcode_qr"),
                product: r.get_str("product_desc"),
                qty: r.get_i32("quantity"),
                action: r.get_str("action"),
                detail_status: r.get_str("detail_status"),
                scan_utc: iso_utc(scan_ts),
                server_utc: iso_utc(server_ts),
                scan_local: local_ts.format("%Y-%m-%d %H:%M:%S").to_string(),
                lat: (r.get_f64("latitude") * 1_000_000.0).round() / 1_000_000.0,
                lon: (r.get_f64("longitude") * 1_000_000.0).round() / 1_000_000.0,
                device: dev.chars().take(12).collect(),
                mock_gps: if r.get_bool("is_mocked_location") {
                    "SI".to_string()
                } else {
                    String::new()
                },
                offline: if r.get_bool("via_offline_batch") {
                    "SI".to_string()
                } else {
                    String::new()
                },
                flags: flags_str,
                rejection: r.get_opt_str("rejection_reason").unwrap_or_default(),
                notes: crate::core::crypto::decrypt_opt_text(
                    settings,
                    company_id,
                    "rejection_notes",
                    r.get_opt_str("rejection_notes"),
                )
                .unwrap_or_default(),
            }
        })
        .collect())
}

pub async fn fetch_route_summary(
    db: &DbPool,
    company_id: Uuid,
    date_from: NaiveDate,
    date_to: NaiveDate,
) -> Result<Vec<RouteSummaryRow>, sqlx::Error> {
    let rows = db
        .fetch_all(
            "SELECT r.route_date, t.license_plate, u.full_name AS driver_name, r.status,
                    COUNT(DISTINCT rd.id) AS lines,
                    COALESCE(SUM(rd.assigned_quantity), 0) AS assigned,
                    COALESCE(SUM(rd.delivered_quantity), 0) AS delivered
             FROM routes r
             LEFT JOIN route_details rd ON rd.route_id = r.id
             JOIN trucks t ON t.id = r.truck_id
             LEFT JOIN users u ON u.id = t.assigned_driver_id
             WHERE r.company_id = $1
               AND r.route_date >= $2
               AND r.route_date <= $3
             GROUP BY r.route_date, t.license_plate, u.full_name, r.status, r.id
             ORDER BY r.route_date, t.license_plate",
            &[
                DbParam::Uuid(company_id),
                DbParam::Date(date_from),
                DbParam::Date(date_to),
            ],
        )
        .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let assigned = r.get_i64("assigned");
            let delivered = r.get_i64("delivered");
            let pct = if assigned > 0 {
                ((delivered as f64 / assigned as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            RouteSummaryRow {
                date: r.get_date("route_date").format("%Y-%m-%d").to_string(),
                truck: r.get_str("license_plate"),
                driver: r
                    .get_opt_str("driver_name")
                    .unwrap_or_else(|| "—".to_string()),
                status: r.get_str("status"),
                lines: r.get_i64("lines"),
                assigned,
                delivered,
                completion_pct: pct,
            }
        })
        .collect())
}

pub fn build_deliveries_xlsx(
    rows: &[DeliveryReportRow],
    summary: &[RouteSummaryRow],
    company_name: &str,
    tz_name: &str,
) -> Result<Vec<u8>, String> {
    let mut wb = Workbook::new();
    let header_fmt = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x1E293B))
        .set_align(FormatAlign::Center);

    // Sheet 1: Entregas
    let ws = wb.add_worksheet();
    ws.set_name("Entregas").map_err(|e| e.to_string())?;
    let headers = [
        "Fecha",
        "Camión",
        "Conductor",
        "Ruta",
        "Código",
        "Producto",
        "Cant.",
        "Acción",
        "Estado",
        "Escaneo (local)",
        "Escaneo (UTC)",
        "Lat",
        "Lon",
        "Dispositivo",
        "GPS Falso",
        "Offline",
        "Señales",
        "Rechazo",
        "Notas",
    ];
    for (col, h) in headers.iter().enumerate() {
        ws.write_string_with_format(0, col as u16, *h, &header_fmt)
            .map_err(|e| e.to_string())?;
        ws.set_column_width(col as u16, 16.0)
            .map_err(|e| e.to_string())?;
    }
    ws.set_freeze_panes(1, 0).map_err(|e| e.to_string())?;

    for (idx, r) in rows.iter().enumerate() {
        let row = (idx + 1) as u32;
        let _ = ws.write_string(row, 0, sanitize_excel_cell(&r.date));
        let _ = ws.write_string(row, 1, sanitize_excel_cell(&r.truck));
        let _ = ws.write_string(row, 2, sanitize_excel_cell(&r.driver));
        let _ = ws.write_string(row, 3, sanitize_excel_cell(&r.route));
        let _ = ws.write_string(row, 4, sanitize_excel_cell(&r.barcode));
        let _ = ws.write_string(row, 5, sanitize_excel_cell(&r.product));
        let _ = ws.write_number(row, 6, r.qty as f64);
        let _ = ws.write_string(row, 7, sanitize_excel_cell(&r.action));
        let _ = ws.write_string(row, 8, sanitize_excel_cell(&r.detail_status));
        let _ = ws.write_string(row, 9, sanitize_excel_cell(&r.scan_local));
        let _ = ws.write_string(row, 10, sanitize_excel_cell(&r.scan_utc));
        let _ = ws.write_number(row, 11, r.lat);
        let _ = ws.write_number(row, 12, r.lon);
        let _ = ws.write_string(row, 13, sanitize_excel_cell(&r.device));
        let _ = ws.write_string(row, 14, sanitize_excel_cell(&r.mock_gps));
        let _ = ws.write_string(row, 15, sanitize_excel_cell(&r.offline));
        let _ = ws.write_string(row, 16, sanitize_excel_cell(&r.flags));
        let _ = ws.write_string(row, 17, sanitize_excel_cell(&r.rejection));
        let _ = ws.write_string(row, 18, sanitize_excel_cell(&r.notes));
    }

    // Sheet 2: Resumen por ruta
    let ws2 = wb.add_worksheet();
    ws2.set_name("Resumen por ruta").map_err(|e| e.to_string())?;
    let headers2 = [
        "Fecha",
        "Camión",
        "Conductor",
        "Estado",
        "Líneas",
        "Asignadas",
        "Entregadas",
        "% Cumplimiento",
    ];
    for (col, h) in headers2.iter().enumerate() {
        ws2.write_string_with_format(0, col as u16, *h, &header_fmt)
            .map_err(|e| e.to_string())?;
        ws2.set_column_width(col as u16, 20.0)
            .map_err(|e| e.to_string())?;
    }
    for (idx, s) in summary.iter().enumerate() {
        let row = (idx + 1) as u32;
        let _ = ws2.write_string(row, 0, sanitize_excel_cell(&s.date));
        let _ = ws2.write_string(row, 1, sanitize_excel_cell(&s.truck));
        let _ = ws2.write_string(row, 2, sanitize_excel_cell(&s.driver));
        let _ = ws2.write_string(row, 3, sanitize_excel_cell(&s.status));
        let _ = ws2.write_number(row, 4, s.lines as f64);
        let _ = ws2.write_number(row, 5, s.assigned as f64);
        let _ = ws2.write_number(row, 6, s.delivered as f64);
        let _ = ws2.write_number(row, 7, s.completion_pct);
    }

    // Sheet 3: Info
    let ws3 = wb.add_worksheet();
    ws3.set_name("Info").map_err(|e| e.to_string())?;
    let _ = ws3.write_string(0, 0, "Empresa");
    let _ = ws3.write_string(0, 1, sanitize_excel_cell(company_name));
    let _ = ws3.write_string(1, 0, "Generado (UTC)");
    let _ = ws3.write_string(1, 1, iso_utc(utcnow()));
    let _ = ws3.write_string(2, 0, "Total eventos");
    let _ = ws3.write_number(2, 1, rows.len() as f64);
    let _ = ws3.write_string(3, 0, "Zona horaria reporte");
    let _ = ws3.write_string(3, 1, tz_name);

    wb.save_to_buffer().map_err(|e| e.to_string())
}

pub fn build_deliveries_pdf(
    rows: &[DeliveryReportRow],
    summary: &[RouteSummaryRow],
    company_name: &str,
    date_from: NaiveDate,
    date_to: NaiveDate,
) -> Vec<u8> {
    // Landscape A4
    let page_w = A4_H;
    let page_h = A4_W;
    let margin = 10.0 * MM;
    let row_h = 5.4 * MM;

    let mut doc = PdfDoc::new(format!(
        "Rutiva - Reporte de entregas {} a {}",
        date_from.format("%Y-%m-%d"),
        date_to.format("%Y-%m-%d")
    ));

    let mut page = PdfPage::new(page_w, page_h);
    let mut y = page_h - 14.0 * MM;

    page.set_fill_rgb(0.06, 0.09, 0.16);
    page.text(
        PdfFont::HelveticaBold,
        15.0,
        margin,
        y,
        "Rutiva · Reporte de entregas",
    );
    y -= 6.0 * MM;
    page.set_fill_rgb(0.3, 0.35, 0.4);
    page.text(
        PdfFont::Helvetica,
        9.0,
        margin,
        y,
        &format!(
            "{company_name} · {} -> {} · {} eventos",
            date_from.format("%Y-%m-%d"),
            date_to.format("%Y-%m-%d"),
            rows.len()
        ),
    );
    y -= 8.0 * MM;

    // Summary table
    page.set_fill_rgb(0.06, 0.09, 0.16);
    page.text(PdfFont::HelveticaBold, 10.0, margin, y, "Cumplimiento por ruta");
    y -= 4.0 * MM;

    let sum_cols: &[(&str, f64)] = &[
        ("Fecha", 26.0 * MM),
        ("Camión", 28.0 * MM),
        ("Conductor", 60.0 * MM),
        ("Estado", 32.0 * MM),
        ("Líneas", 24.0 * MM),
        ("Asignadas", 30.0 * MM),
        ("Entregadas", 32.0 * MM),
        ("%", 26.0 * MM),
    ];

    draw_table_header(&mut page, margin, y, row_h, sum_cols, (0.06, 0.09, 0.16));
    y -= row_h;

    if summary.is_empty() {
        draw_table_row(
            &mut page,
            margin,
            y,
            row_h,
            sum_cols,
            &["—", "—", "—", "—", "0", "0", "0", "0%"],
            false,
        );
        y -= row_h;
    } else {
        for (i, s) in summary.iter().take(40).enumerate() {
            if y < 22.0 * MM {
                doc.add_page(page);
                page = PdfPage::new(page_w, page_h);
                y = page_h - 14.0 * MM;
                draw_table_header(&mut page, margin, y, row_h, sum_cols, (0.06, 0.09, 0.16));
                y -= row_h;
            }
            let driver_short: String = s.driver.chars().take(26).collect();
            let lines_s = s.lines.to_string();
            let assigned_s = s.assigned.to_string();
            let delivered_s = s.delivered.to_string();
            let pct_s = format!("{}%", s.completion_pct);
            draw_table_row(
                &mut page,
                margin,
                y,
                row_h,
                sum_cols,
                &[
                    &s.date,
                    &s.truck,
                    &driver_short,
                    &s.status,
                    &lines_s,
                    &assigned_s,
                    &delivered_s,
                    &pct_s,
                ],
                i % 2 == 1,
            );
            y -= row_h;
        }
    }

    y -= 6.0 * MM;
    if y < 30.0 * MM {
        doc.add_page(page);
        page = PdfPage::new(page_w, page_h);
        y = page_h - 14.0 * MM;
    }

    page.set_fill_rgb(0.06, 0.09, 0.16);
    page.text(PdfFont::HelveticaBold, 10.0, margin, y, "Detalle de escaneos");
    y -= 4.0 * MM;

    let det_cols: &[(&str, f64)] = &[
        ("Fecha", 24.0 * MM),
        ("Camión", 24.0 * MM),
        ("Producto", 62.0 * MM),
        ("Código", 34.0 * MM),
        ("Acción", 22.0 * MM),
        ("Hora", 22.0 * MM),
        ("Lat", 22.0 * MM),
        ("Lon", 22.0 * MM),
        ("Señales", 44.0 * MM),
    ];

    draw_table_header(&mut page, margin, y, row_h, det_cols, (0.11, 0.31, 0.85));
    y -= row_h;

    for (i, r) in rows.iter().take(600).enumerate() {
        if y < 16.0 * MM {
            doc.add_page(page);
            page = PdfPage::new(page_w, page_h);
            y = page_h - 14.0 * MM;
            draw_table_header(&mut page, margin, y, row_h, det_cols, (0.11, 0.31, 0.85));
            y -= row_h;
        }
        let prod_short: String = r.product.chars().take(30).collect();
        let code_short: String = r.barcode.chars().take(18).collect();
        let time_short: String = r.scan_local.chars().skip(11).take(8).collect();
        let lat_s = format!("{:.5}", r.lat);
        let lon_s = format!("{:.5}", r.lon);
        let flags_short: String = r.flags.chars().take(26).collect();

        draw_table_row(
            &mut page,
            margin,
            y,
            row_h,
            det_cols,
            &[
                &r.date,
                &r.truck,
                &prod_short,
                &code_short,
                &r.action,
                &time_short,
                &lat_s,
                &lon_s,
                &flags_short,
            ],
            i % 2 == 1,
        );
        y -= row_h;
    }

    if rows.len() > 600 {
        y -= 4.0 * MM;
        page.set_fill_rgb(0.3, 0.35, 0.4);
        page.text(
            PdfFont::HelveticaOblique,
            8.0,
            margin,
            y.max(10.0 * MM),
            &format!(
                "Mostrando 600 de {} eventos. Use el export Excel para el detalle completo.",
                rows.len()
            ),
        );
    }

    doc.add_page(page);
    doc.finish()
}

fn draw_table_header(
    page: &mut PdfPage,
    x0: f64,
    y_top: f64,
    h: f64,
    cols: &[(&str, f64)],
    bg: (f64, f64, f64),
) {
    let total_w: f64 = cols.iter().map(|(_, w)| *w).sum();
    page.set_fill_rgb(bg.0, bg.1, bg.2);
    page.rect(x0, y_top - h, total_w, h, true, false);
    page.set_fill_rgb(1.0, 1.0, 1.0);
    let mut x = x0;
    for (label, w) in cols {
        page.text(PdfFont::HelveticaBold, 7.5, x + 2.0, y_top - h + 4.5, label);
        x += *w;
    }
}

fn draw_table_row(
    page: &mut PdfPage,
    x0: f64,
    y_top: f64,
    h: f64,
    cols: &[(&str, f64)],
    values: &[&str],
    shaded: bool,
) {
    let total_w: f64 = cols.iter().map(|(_, w)| *w).sum();
    if shaded {
        page.set_fill_rgb(0.95, 0.96, 0.98);
        page.rect(x0, y_top - h, total_w, h, true, false);
    }
    page.set_stroke_rgb(0.8, 0.84, 0.88);
    page.set_line_width(0.25);
    page.rect(x0, y_top - h, total_w, h, false, true);

    page.set_fill_rgb(0.08, 0.1, 0.14);
    let mut x = x0;
    for ((_, w), val) in cols.iter().zip(values.iter()) {
        page.text(PdfFont::Helvetica, 7.2, x + 2.0, y_top - h + 4.2, val);
        x += *w;
    }
}
