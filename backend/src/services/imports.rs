//! Bulk product import from CSV or Excel (.xlsx/.xlsm).

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use calamine::{Data, Reader, open_workbook_auto_from_rs};

pub const CSV_TEMPLATE: &str = "barcode_qr,description,unit,weight\n\
7592001000019,Leche entera UHT 1L x12,BOX,12.5\n\
7592001000026,Agua mineral 600 ml x24,PACK,14.4\n";

#[derive(Debug, Clone)]
pub struct ImportedProductRow {
    pub barcode_qr: String,
    pub description: String,
    pub unit: String,
    pub weight: f64,
}

#[derive(Debug)]
pub enum ImportErr {
    Parse(String),
    Row(String),
}

pub fn parse_products_file(
    filename: &str,
    content: &[u8],
) -> Result<Vec<ImportedProductRow>, ImportErr> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".xlsx") || lower.ends_with(".xlsm") {
        parse_xlsx(content)
    } else {
        parse_csv(content)
    }
}

fn normalize_row(
    raw: &HashMap<String, String>,
    row_number: usize,
) -> Result<ImportedProductRow, ImportErr> {
    let barcode = raw
        .get("barcode_qr")
        .or_else(|| raw.get("barcode"))
        .or_else(|| raw.get("codigo"))
        .map(|s| s.trim())
        .unwrap_or("");
    let description = raw
        .get("description")
        .or_else(|| raw.get("descripcion"))
        .map(|s| s.trim())
        .unwrap_or("");

    if barcode.is_empty() {
        return Err(ImportErr::Row(format!("Fila {row_number}: barcode_qr vacío.")));
    }
    if description.is_empty() {
        return Err(ImportErr::Row(format!("Fila {row_number}: description vacía.")));
    }

    let unit_raw = raw
        .get("unit")
        .or_else(|| raw.get("unidad"))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("UNIT");

    let weight_raw = raw
        .get("weight")
        .or_else(|| raw.get("peso"))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("0");

    let normalized_weight = weight_raw.replace(',', ".");
    let weight: f64 = normalized_weight.parse().map_err(|_| {
        ImportErr::Row(format!("Fila {row_number}: weight inválido ({weight_raw:?})."))
    })?;
    if !weight.is_finite() || weight < 0.0 {
        return Err(ImportErr::Row(format!(
            "Fila {row_number}: weight inválido ({weight_raw:?})."
        )));
    }

    Ok(ImportedProductRow {
        barcode_qr: barcode.chars().take(255).collect(),
        description: description.chars().take(300).collect(),
        unit: unit_raw.to_uppercase().chars().take(20).collect(),
        weight,
    })
}

fn decode_text(content: &[u8]) -> String {
    let bytes = content.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(content);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

fn sniff_delimiter(sample: &str) -> u8 {
    let first_line = sample.lines().next().unwrap_or("");
    let counts = [
        (b',', first_line.matches(',').count()),
        (b';', first_line.matches(';').count()),
        (b'\t', first_line.matches('\t').count()),
    ];
    counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .filter(|(_, c)| *c > 0)
        .map(|(d, _)| d)
        .unwrap_or(b',')
}

fn parse_csv(content: &[u8]) -> Result<Vec<ImportedProductRow>, ImportErr> {
    let text = decode_text(content);
    let delim = sniff_delimiter(&text);
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delim)
        .flexible(true)
        .from_reader(text.as_bytes());

    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| ImportErr::Parse(format!("Error leyendo CSV: {e}")))?
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();

    if headers.is_empty() || headers.iter().all(|h| h.is_empty()) {
        return Err(ImportErr::Parse("El CSV no tiene encabezados.".to_string()));
    }

    let header_set: HashSet<&str> = headers.iter().map(|s| s.as_str()).collect();
    if !header_set.contains("barcode_qr") || !header_set.contains("description") {
        let mut sorted: Vec<&str> = header_set.into_iter().filter(|h| !h.is_empty()).collect();
        sorted.sort();
        return Err(ImportErr::Parse(format!(
            "Encabezados requeridos: ['barcode_qr', 'description']. Recibidos: {:?}.",
            sorted
        )));
    }

    let mut rows = Vec::new();
    for (idx, result) in rdr.records().enumerate() {
        let record = result.map_err(|e| ImportErr::Parse(format!("Error CSV fila {}: {e}", idx + 2)))?;
        if record.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let mut map = HashMap::new();
        for (i, h) in headers.iter().enumerate() {
            if !h.is_empty() {
                map.insert(h.clone(), record.get(i).unwrap_or("").to_string());
            }
        }
        rows.push(normalize_row(&map, idx + 2)?);
    }
    Ok(rows)
}

fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => {
            if f.fract() == 0.0 && *f >= i64::MIN as f64 && *f <= i64::MAX as f64 {
                format!("{}", *f as i64)
            } else {
                format!("{f}")
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

fn parse_xlsx(content: &[u8]) -> Result<Vec<ImportedProductRow>, ImportErr> {
    let mut wb = open_workbook_auto_from_rs(Cursor::new(content))
        .map_err(|e| ImportErr::Parse(format!("No se pudo leer el archivo Excel: {e}")))?;

    let first_sheet = wb
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| ImportErr::Parse("El archivo Excel está vacío.".to_string()))?;

    let range = wb
        .worksheet_range(&first_sheet)
        .map_err(|e| ImportErr::Parse(format!("No se pudo leer la hoja Excel: {e}")))?;

    let mut iter = range.rows();
    let Some(header_row) = iter.next() else {
        return Err(ImportErr::Parse("El archivo Excel está vacío.".to_string()));
    };

    let headers: Vec<String> = header_row
        .iter()
        .map(|c| cell_to_string(c).trim().to_lowercase())
        .collect();
    let header_set: HashSet<&str> = headers.iter().map(|s| s.as_str()).collect();
    if !header_set.contains("barcode_qr") || !header_set.contains("description") {
        return Err(ImportErr::Parse(format!(
            "Encabezados requeridos: ['barcode_qr', 'description']. Recibidos: {:?}.",
            headers
        )));
    }

    let mut rows = Vec::new();
    for (idx, values) in iter.enumerate() {
        if values.iter().all(|c| matches!(c, Data::Empty) || cell_to_string(c).trim().is_empty()) {
            continue;
        }
        let mut map = HashMap::new();
        for (i, h) in headers.iter().enumerate() {
            if !h.is_empty() {
                let v = values.get(i).map(cell_to_string).unwrap_or_default();
                map.insert(h.clone(), v);
            }
        }
        rows.push(normalize_row(&map, idx + 2)?);
    }
    Ok(rows)
}
