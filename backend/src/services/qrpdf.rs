//! QR code PNG rendering and A4 3x8 sticker label sheet PDF generation.

use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder};
use qrcode::{Color, EcLevel, QrCode};

use crate::services::pdf_writer::{A4_H, A4_W, MM, PdfDoc, PdfFont, PdfPage};

#[derive(Debug, Clone)]
pub struct QrLabelItem {
    pub payload: String,
    pub title: String,
    pub subtitle: String,
    pub kind: String,
}

fn qr_gray_matrix(data: &str, box_size: u32, border: u32) -> (u32, u32, Vec<u8>) {
    let code = QrCode::with_error_correction_level(data.as_bytes(), EcLevel::M)
        .or_else(|_| QrCode::new(data.as_bytes()))
        .expect("QR generation should not fail for valid payload");
    let modules = code.width() as u32;
    let total = (modules + 2 * border) * box_size;
    let mut pixels = vec![255u8; (total * total) as usize];

    for my in 0..modules {
        for mx in 0..modules {
            if code[(mx as usize, my as usize)] == Color::Dark {
                let px0 = (mx + border) * box_size;
                let py0 = (my + border) * box_size;
                for dy in 0..box_size {
                    let row_start = ((py0 + dy) * total + px0) as usize;
                    for dx in 0..box_size {
                        pixels[row_start + dx as usize] = 0u8;
                    }
                }
            }
        }
    }
    (total, total, pixels)
}

pub fn qr_png_bytes(data: &str, box_size: u32, border: u32) -> Vec<u8> {
    let (w, h, gray) = qr_gray_matrix(data, box_size, border);
    let mut out = Vec::new();
    let encoder = PngEncoder::new(&mut out);
    encoder
        .write_image(&gray, w, h, ColorType::L8.into())
        .expect("PNG encode failed");
    out
}

pub fn generate_qr_label_sheet(items: &[QrLabelItem], title: &str) -> Vec<u8> {
    let mut doc = PdfDoc::new(title);
    let margin_x = 12.0 * MM;
    let margin_y = 14.0 * MM;
    let label_w = 63.0 * MM;
    let label_h = 33.0 * MM;
    let cols = 3usize;
    let rows = 8usize;
    let qr_size = 26.0 * MM;
    let per_page = cols * rows;

    if items.is_empty() {
        let mut page = PdfPage::new(A4_W, A4_H);
        draw_header(&mut page, title, 1);
        page.set_fill_rgb(0.0, 0.0, 0.0);
        page.text(
            PdfFont::Helvetica,
            11.0,
            margin_x,
            A4_H - 30.0 * MM,
            "No hay ítems seleccionados.",
        );
        doc.add_page(page);
        return doc.finish();
    }

    for (page_idx, chunk) in items.chunks(per_page).enumerate() {
        let mut page = PdfPage::new(A4_W, A4_H);
        draw_header(&mut page, title, page_idx + 1);

        for (slot, item) in chunk.iter().enumerate() {
            let col = slot % cols;
            let row = slot / cols;
            let x = margin_x + (col as f64) * label_w;
            let y = A4_H - margin_y - ((row + 1) as f64) * label_h + 2.0 * MM;
            draw_label(&mut page, x, y, label_w, label_h, qr_size, item);
        }

        doc.add_page(page);
    }

    doc.finish()
}

fn draw_header(page: &mut PdfPage, title: &str, page_index: usize) {
    page.set_fill_rgb(0.0, 0.0, 0.0);
    page.text(PdfFont::HelveticaBold, 12.0, 12.0 * MM, A4_H - 10.0 * MM, title);
    page.text_right(
        PdfFont::Helvetica,
        8.0,
        A4_W - 12.0 * MM,
        A4_H - 10.0 * MM,
        &format!("Página {page_index}"),
    );
    page.set_stroke_rgb(0.8, 0.8, 0.8);
    page.set_line_width(0.5);
    page.line(12.0 * MM, A4_H - 12.0 * MM, A4_W - 12.0 * MM, A4_H - 12.0 * MM);
}

fn draw_label(
    page: &mut PdfPage,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    qr_size: f64,
    item: &QrLabelItem,
) {
    page.set_stroke_rgb(0.88, 0.9, 0.92);
    page.set_line_width(0.6);
    page.rect(x + 1.0 * MM, y + 1.0 * MM, w - 4.0 * MM, h - 3.0 * MM, false, true);

    let (qw, qh, gray) = qr_gray_matrix(&item.payload, 4, 1);
    page.draw_gray_image(
        x + 3.0 * MM,
        y + 3.5 * MM,
        qr_size,
        qr_size,
        qw,
        qh,
        gray,
    );

    let text_x = x + qr_size + 5.0 * MM;
    let kind = item.kind.to_uppercase();
    if !kind.is_empty() {
        page.set_fill_rgb(0.42, 0.45, 0.5);
        page.text(PdfFont::HelveticaBold, 6.5, text_x, y + h - 6.0 * MM, &kind);
    }

    page.set_fill_rgb(0.0, 0.0, 0.0);
    page.text(
        PdfFont::CourierBold,
        8.5,
        text_x,
        y + h - 11.0 * MM,
        &clip(&item.payload, 22),
    );

    let mut line_y = y + h - 16.0 * MM;
    for line in wrap(&item.title, 24, 2) {
        page.text(PdfFont::Helvetica, 8.0, text_x, line_y, &line);
        line_y -= 3.6 * MM;
    }

    if !item.subtitle.is_empty() {
        page.set_fill_rgb(0.42, 0.45, 0.5);
        page.text(
            PdfFont::HelveticaOblique,
            6.5,
            text_x,
            line_y,
            &clip(&item.subtitle, 26),
        );
    }
}

fn clip(text: &str, max_len: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_len {
        text.to_string()
    } else {
        let mut s: String = chars[..max_len.saturating_sub(1)].iter().collect();
        s.push('…');
        s
    }
}

fn wrap(text: &str, width: usize, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if candidate.chars().count() <= width {
            current = candidate;
        } else {
            if !current.is_empty() {
                lines.push(current);
            }
            current = word.to_string();
        }
        if lines.len() == max_lines {
            break;
        }
    }
    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}
