//! Lightweight pure-Rust PDF 1.4 generator with WinAnsiEncoding (Spanish accents),
//! built-in standard Type1 fonts (Helvetica, Helvetica-Bold, Helvetica-Oblique, Courier-Bold),
//! vector drawing, and embedded Grayscale/RGB image XObjects (for QR codes).

use std::fmt::Write as _;
use std::io::Write as _;

use flate2::Compression;
use flate2::write::ZlibEncoder;

pub const MM: f64 = 72.0 / 25.4;
pub const A4_W: f64 = 210.0 * MM;
pub const A4_H: f64 = 297.0 * MM;

#[derive(Debug, Clone, Copy)]
pub enum PdfFont {
    Helvetica,
    HelveticaBold,
    HelveticaOblique,
    CourierBold,
}

impl PdfFont {
    fn tag(self) -> &'static str {
        match self {
            Self::Helvetica => "/F1",
            Self::HelveticaBold => "/F2",
            Self::HelveticaOblique => "/F3",
            Self::CourierBold => "/F4",
        }
    }
}

struct PdfImage {
    name: String,
    width: u32,
    height: u32,
    gray_pixels: Vec<u8>,
}

pub struct PdfPage {
    pub width: f64,
    pub height: f64,
    stream: String,
    images: Vec<PdfImage>,
}

impl PdfPage {
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            stream: String::new(),
            images: Vec::new(),
        }
    }

    pub fn set_fill_rgb(&mut self, r: f64, g: f64, b: f64) {
        let _ = writeln!(self.stream, "{r:.3} {g:.3} {b:.3} rg");
    }

    pub fn set_stroke_rgb(&mut self, r: f64, g: f64, b: f64) {
        let _ = writeln!(self.stream, "{r:.3} {g:.3} {b:.3} RG");
    }

    pub fn set_line_width(&mut self, w: f64) {
        let _ = writeln!(self.stream, "{w:.2} w");
    }

    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) {
        let _ = writeln!(self.stream, "{x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S");
    }

    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: bool, stroke: bool) {
        let op = match (fill, stroke) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            (false, false) => return,
        };
        let _ = writeln!(self.stream, "{x:.2} {y:.2} {w:.2} {h:.2} re {op}");
    }

    pub fn text(&mut self, font: PdfFont, size: f64, x: f64, y: f64, s: &str) {
        let escaped = encode_winansi_pdf_string(s);
        let _ = writeln!(
            self.stream,
            "BT {} {size:.1} Tf {x:.2} {y:.2} Td ({escaped}) Tj ET",
            font.tag()
        );
    }

    pub fn text_right(&mut self, font: PdfFont, size: f64, right_x: f64, y: f64, s: &str) {
        let approx_w = s.chars().count() as f64 * size * 0.52;
        self.text(font, size, (right_x - approx_w).max(0.0), y, s);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_gray_image(
        &mut self,
        x: f64,
        y: f64,
        draw_w: f64,
        draw_h: f64,
        px_w: u32,
        px_h: u32,
        gray_pixels: Vec<u8>,
    ) {
        let name = format!("Im{}", self.images.len() + 1);
        let _ = writeln!(
            self.stream,
            "q {draw_w:.2} 0 0 {draw_h:.2} {x:.2} {y:.2} cm /{name} Do Q"
        );
        self.images.push(PdfImage {
            name,
            width: px_w,
            height: px_h,
            gray_pixels,
        });
    }
}

pub struct PdfDoc {
    title: String,
    pages: Vec<PdfPage>,
}

impl PdfDoc {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            pages: Vec::new(),
        }
    }

    pub fn add_page(&mut self, page: PdfPage) {
        self.pages.push(page);
    }

    pub fn finish(self) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

        // Fixed object IDs:
        // 1: Catalog
        // 2: Pages
        // 3: Info
        // 4..=7: Standard fonts F1..F4
        let mut objects: Vec<Vec<u8>> = Vec::new();
        // Reserve indices 1..=7 (0-based Vec index = obj_id - 1)
        objects.resize(7, Vec::new());

        let mut page_obj_ids = Vec::with_capacity(self.pages.len());

        for page in self.pages {
            let mut xobj_refs = String::new();
            for img in page.images {
                let img_id = objects.len() + 1;
                let compressed = zlib_compress(&img.gray_pixels);
                let mut obj = format!(
                    "<< /Type /XObject /Subtype /Image /Width {} /Height {} \
                     /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                    img.width,
                    img.height,
                    compressed.len()
                )
                .into_bytes();
                obj.extend_from_slice(&compressed);
                obj.extend_from_slice(b"\nendstream");
                objects.push(obj);
                let _ = write!(xobj_refs, "/{} {img_id} 0 R ", img.name);
            }

            let content_id = objects.len() + 1;
            let compressed_stream = zlib_compress(page.stream.as_bytes());
            let mut content_obj = format!(
                "<< /Filter /FlateDecode /Length {} >>\nstream\n",
                compressed_stream.len()
            )
            .into_bytes();
            content_obj.extend_from_slice(&compressed_stream);
            content_obj.extend_from_slice(b"\nendstream");
            objects.push(content_obj);

            let page_id = objects.len() + 1;
            let xobj_dict = if xobj_refs.is_empty() {
                String::new()
            } else {
                format!("/XObject << {xobj_refs}>> ")
            };
            let page_obj = format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] \
                 /Resources << /Font << /F1 4 0 R /F2 5 0 R /F3 6 0 R /F4 7 0 R >> {xobj_dict}>> \
                 /Contents {content_id} 0 R >>",
                page.width, page.height
            )
            .into_bytes();
            objects.push(page_obj);
            page_obj_ids.push(page_id);
        }

        let kids = page_obj_ids
            .iter()
            .map(|id| format!("{id} 0 R"))
            .collect::<Vec<_>>()
            .join(" ");

        objects[0] = b"<< /Type /Catalog /Pages 2 0 R >>".to_vec();
        objects[1] = format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} >>",
            page_obj_ids.len()
        )
        .into_bytes();
        objects[2] = format!(
            "<< /Title ({}) /Producer (Rutiva Rust PDF) >>",
            encode_winansi_pdf_string(&self.title)
        )
        .into_bytes();
        objects[3] =
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
                .to_vec();
        objects[4] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec();
        objects[5] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Oblique /Encoding /WinAnsiEncoding >>".to_vec();
        objects[6] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>".to_vec();

        let mut offsets = Vec::with_capacity(objects.len() + 1);
        offsets.push(0usize);
        for (idx, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            let obj_num = idx + 1;
            out.extend_from_slice(format!("{obj_num} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }

        let xref_offset = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for off in &offsets[1..] {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}

fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_else(|_| data.to_vec())
}

fn encode_winansi_pdf_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let byte: u8 = match ch {
            '\u{2026}' => 0x85, // …
            '\u{2014}' => 0x97, // —
            '\u{2013}' => 0x96, // –
            '\u{2022}' => 0x95, // •
            '\u{00B7}' => 0xB7, // ·
            '\u{2192}' => {
                out.push_str("->");
                continue;
            }
            c if (c as u32) <= 0xFF => c as u8,
            _ => b'?',
        };
        match byte {
            b'(' => out.push_str("\\("),
            b')' => out.push_str("\\)"),
            b'\\' => out.push_str("\\\\"),
            b if (0x20..=0x7E).contains(&b) => out.push(b as char),
            b => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out
}
