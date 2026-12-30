//! Bulk imports from CSV or Excel (.xlsx/.xlsm) for products, users, trucks, and manifests.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use calamine::{Data, Reader, open_workbook_auto_from_rs};

use crate::core::security::is_valid_pin_format;
use crate::models::Role;

pub const CSV_TEMPLATE: &str = "barcode_qr,description,unit,weight\n\
7592001000019,Leche entera UHT 1L x12,BOX,12.5\n\
7592001000026,Agua mineral 600 ml x24,PACK,14.4\n";

pub const USERS_CSV_TEMPLATE: &str = "user_cedula,full_name,role,pin\n\
1000000010,Carlos Mendoza,DRIVER,1234\n\
1000000011,María Rojas,WAREHOUSE,5678\n";

pub const TRUCKS_CSV_TEMPLATE: &str = "license_plate,model,driver_cedula\n\
P84LS6V,Chevrolet NHR,1000000010\n\
A12BC3D,Isuzu NPR,\n";

pub const MANIFEST_CSV_TEMPLATE: &str = "barcode_qr,quantity\n\
7592001000019,10\n\
7592001000026,25\n";

#[derive(Debug, Clone)]
pub struct ImportedProductRow {
    pub barcode_qr: String,
    pub description: String,
    pub unit: String,
    pub weight: f64,
}

#[derive(Debug, Clone)]
pub struct ImportedUserRow {
    pub row_number: usize,
    pub user_cedula: String,
    pub full_name: String,
    pub role: Role,
    pub pin: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedUsers {
    pub rows: Vec<ImportedUserRow>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ImportedTruckRow {
    pub row_number: usize,
    pub license_plate: String,
    pub model: Option<String>,
    pub driver_cedula: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedTrucks {
    pub rows: Vec<ImportedTruckRow>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ImportedManifestRow {
    pub row_number: usize,
    pub barcode_qr: String,
    pub quantity: i32,
}

#[derive(Debug, Clone)]
pub struct ParsedManifest {
    pub rows: Vec<ImportedManifestRow>,
    pub errors: Vec<String>,
}

#[derive(Debug)]
pub enum ImportErr {
    Parse(String),
    Row(String),
}

struct ParsedTable {
    headers: Vec<String>,
    rows: Vec<(usize, HashMap<String, String>)>,
}

fn has_any_header(header_set: &HashSet<&str>, aliases: &[&str]) -> bool {
    aliases.iter().any(|alias| header_set.contains(alias))
}

fn first_field<'a>(raw: &'a HashMap<String, String>, aliases: &[&str]) -> Option<&'a str> {
    for alias in aliases {
        if let Some(val) = raw.get(*alias) {
            return Some(val.trim());
        }
    }
    None
}

fn sorted_headers(header_set: &HashSet<&str>) -> Vec<String> {
    let mut sorted: Vec<String> = header_set
        .iter()
        .filter(|h| !h.is_empty())
        .map(|h| (*h).to_string())
        .collect();
    sorted.sort();
    sorted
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

fn parse_table_csv(content: &[u8]) -> Result<ParsedTable, ImportErr> {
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

    let mut rows = Vec::new();
    for (idx, result) in rdr.records().enumerate() {
        let record =
            result.map_err(|e| ImportErr::Parse(format!("Error CSV fila {}: {e}", idx + 2)))?;
        if record.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let mut map = HashMap::new();
        for (i, h) in headers.iter().enumerate() {
            if !h.is_empty() {
                map.insert(h.clone(), record.get(i).unwrap_or("").to_string());
            }
        }
        rows.push((idx + 2, map));
    }

    Ok(ParsedTable { headers, rows })
}

fn parse_table_xlsx(content: &[u8]) -> Result<ParsedTable, ImportErr> {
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

    if headers.is_empty() || headers.iter().all(|h| h.is_empty()) {
        return Err(ImportErr::Parse(
            "El archivo Excel no tiene encabezados.".to_string(),
        ));
    }

    let mut rows = Vec::new();
    for (idx, values) in iter.enumerate() {
        if values
            .iter()
            .all(|c| matches!(c, Data::Empty) || cell_to_string(c).trim().is_empty())
        {
            continue;
        }
        let mut map = HashMap::new();
        for (i, h) in headers.iter().enumerate() {
            if !h.is_empty() {
                let v = values.get(i).map(cell_to_string).unwrap_or_default();
                map.insert(h.clone(), v);
            }
        }
        rows.push((idx + 2, map));
    }

    Ok(ParsedTable { headers, rows })
}

fn parse_table(filename: &str, content: &[u8]) -> Result<ParsedTable, ImportErr> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".xlsx") || lower.ends_with(".xlsm") {
        parse_table_xlsx(content)
    } else {
        parse_table_csv(content)
    }
}

// ---------------------------------------------------------------- products --

const PRODUCT_BARCODE_ALIASES: &[&str] = &["barcode_qr", "barcode", "codigo", "sku"];
const PRODUCT_DESC_ALIASES: &[&str] = &["description", "descripcion", "nombre", "producto"];
const PRODUCT_UNIT_ALIASES: &[&str] = &["unit", "unidad"];
const PRODUCT_WEIGHT_ALIASES: &[&str] = &["weight", "peso"];

pub fn parse_products_file(
    filename: &str,
    content: &[u8],
) -> Result<Vec<ImportedProductRow>, ImportErr> {
    let table = parse_table(filename, content)?;
    let header_set: HashSet<&str> = table.headers.iter().map(|s| s.as_str()).collect();
    if !has_any_header(&header_set, PRODUCT_BARCODE_ALIASES)
        || !has_any_header(&header_set, PRODUCT_DESC_ALIASES)
    {
        return Err(ImportErr::Parse(format!(
            "Encabezados requeridos: ['barcode_qr', 'description']. Recibidos: {:?}.",
            sorted_headers(&header_set)
        )));
    }

    let mut rows = Vec::with_capacity(table.rows.len());
    for (row_number, map) in &table.rows {
        rows.push(normalize_product_row(map, *row_number)?);
    }
    Ok(rows)
}

fn normalize_product_row(
    raw: &HashMap<String, String>,
    row_number: usize,
) -> Result<ImportedProductRow, ImportErr> {
    let barcode = first_field(raw, PRODUCT_BARCODE_ALIASES).unwrap_or("");
    let description = first_field(raw, PRODUCT_DESC_ALIASES).unwrap_or("");

    if barcode.is_empty() {
        return Err(ImportErr::Row(format!(
            "Fila {row_number}: barcode_qr vacío."
        )));
    }
    if description.is_empty() {
        return Err(ImportErr::Row(format!(
            "Fila {row_number}: description vacía."
        )));
    }

    let unit_raw = first_field(raw, PRODUCT_UNIT_ALIASES)
        .filter(|s| !s.is_empty())
        .unwrap_or("UNIT");

    let weight_raw = first_field(raw, PRODUCT_WEIGHT_ALIASES)
        .filter(|s| !s.is_empty())
        .unwrap_or("0");

    let normalized_weight = weight_raw.replace(',', ".");
    let weight: f64 = normalized_weight.parse().map_err(|_| {
        ImportErr::Row(format!(
            "Fila {row_number}: weight inválido ({weight_raw:?})."
        ))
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

// ------------------------------------------------------------------- users --

const USER_CEDULA_ALIASES: &[&str] = &["user_cedula", "cedula", "documento", "dni", "ci"];
const USER_NAME_ALIASES: &[&str] = &["full_name", "nombre", "nombre_completo", "name"];
const USER_ROLE_ALIASES: &[&str] = &["role", "rol", "cargo", "perfil"];
const USER_PIN_ALIASES: &[&str] = &["pin", "clave"];

fn parse_role(raw: &str) -> Option<Role> {
    match raw.trim().to_uppercase().as_str() {
        "" | "DRIVER" | "CONDUCTOR" | "CONDUCTORA" | "CHOFER" | "REPARTIDOR" => Some(Role::Driver),
        "WAREHOUSE" | "BODEGA" | "ALMACEN" | "ALMACÉN" | "DESPACHO" => Some(Role::Warehouse),
        "ADMIN" | "ADMINISTRADOR" | "ADMINISTRADORA" => Some(Role::Admin),
        _ => None,
    }
}

pub fn parse_users_file(filename: &str, content: &[u8]) -> Result<ParsedUsers, ImportErr> {
    let table = parse_table(filename, content)?;
    let header_set: HashSet<&str> = table.headers.iter().map(|s| s.as_str()).collect();
    if !has_any_header(&header_set, USER_CEDULA_ALIASES)
        || !has_any_header(&header_set, USER_NAME_ALIASES)
    {
        return Err(ImportErr::Parse(format!(
            "Encabezados requeridos: ['user_cedula', 'full_name']. Recibidos: {:?}.",
            sorted_headers(&header_set)
        )));
    }

    let mut rows = Vec::new();
    let mut errors = Vec::new();

    for (row_number, map) in &table.rows {
        let cedula = first_field(map, USER_CEDULA_ALIASES).unwrap_or("");
        let full_name = first_field(map, USER_NAME_ALIASES).unwrap_or("");
        let role_raw = first_field(map, USER_ROLE_ALIASES).unwrap_or("");
        let pin_raw = first_field(map, USER_PIN_ALIASES).unwrap_or("");

        let c_len = cedula.chars().count();
        if !(3..=32).contains(&c_len) {
            errors.push(format!(
                "Fila {row_number}: user_cedula debe tener entre 3 y 32 caracteres."
            ));
            continue;
        }
        let n_len = full_name.chars().count();
        if !(3..=200).contains(&n_len) {
            errors.push(format!(
                "Fila {row_number}: full_name debe tener entre 3 y 200 caracteres."
            ));
            continue;
        }
        let Some(role) = parse_role(role_raw) else {
            errors.push(format!(
                "Fila {row_number}: role inválido ({role_raw:?}). Use ADMIN, WAREHOUSE o DRIVER."
            ));
            continue;
        };

        let pin = if pin_raw.is_empty() {
            None
        } else if is_valid_pin_format(pin_raw) {
            Some(pin_raw.to_string())
        } else {
            errors.push(format!(
                "Fila {row_number}: pin debe tener exactamente 4 dígitos (si comienza por 0, formatee la celda como texto)."
            ));
            continue;
        };

        rows.push(ImportedUserRow {
            row_number: *row_number,
            user_cedula: cedula.to_string(),
            full_name: full_name.to_string(),
            role,
            pin,
        });
    }

    Ok(ParsedUsers { rows, errors })
}

// ------------------------------------------------------------------ trucks --

const TRUCK_PLATE_ALIASES: &[&str] = &["license_plate", "placa", "patente", "matricula", "matrícula"];
const TRUCK_MODEL_ALIASES: &[&str] = &["model", "modelo", "vehiculo", "vehículo", "marca"];
const TRUCK_DRIVER_ALIASES: &[&str] = &[
    "driver_cedula",
    "conductor_cedula",
    "cedula_conductor",
    "chofer_cedula",
    "conductor",
    "cedula",
];

pub fn parse_trucks_file(filename: &str, content: &[u8]) -> Result<ParsedTrucks, ImportErr> {
    let table = parse_table(filename, content)?;
    let header_set: HashSet<&str> = table.headers.iter().map(|s| s.as_str()).collect();
    if !has_any_header(&header_set, TRUCK_PLATE_ALIASES) {
        return Err(ImportErr::Parse(format!(
            "Encabezado requerido: ['license_plate']. Recibidos: {:?}.",
            sorted_headers(&header_set)
        )));
    }

    let mut rows = Vec::new();
    let mut errors = Vec::new();

    for (row_number, map) in &table.rows {
        let plate_raw = first_field(map, TRUCK_PLATE_ALIASES).unwrap_or("");
        let plate = plate_raw.to_uppercase();
        let p_len = plate.chars().count();
        if !(2..=20).contains(&p_len) {
            errors.push(format!(
                "Fila {row_number}: license_plate debe tener entre 2 y 20 caracteres."
            ));
            continue;
        }

        let model = first_field(map, TRUCK_MODEL_ALIASES)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(100).collect());

        let driver_cedula = first_field(map, TRUCK_DRIVER_ALIASES)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());

        rows.push(ImportedTruckRow {
            row_number: *row_number,
            license_plate: plate,
            model,
            driver_cedula,
        });
    }

    Ok(ParsedTrucks { rows, errors })
}

// --------------------------------------------------------------- manifests --

const MANIFEST_BARCODE_ALIASES: &[&str] = &["barcode_qr", "barcode", "codigo", "sku"];
const MANIFEST_QTY_ALIASES: &[&str] = &["quantity", "cantidad", "qty"];

pub fn parse_manifest_file(filename: &str, content: &[u8]) -> Result<ParsedManifest, ImportErr> {
    let table = parse_table(filename, content)?;
    let header_set: HashSet<&str> = table.headers.iter().map(|s| s.as_str()).collect();
    if !has_any_header(&header_set, MANIFEST_BARCODE_ALIASES)
        || !has_any_header(&header_set, MANIFEST_QTY_ALIASES)
    {
        return Err(ImportErr::Parse(format!(
            "Encabezados requeridos: ['barcode_qr', 'quantity']. Recibidos: {:?}.",
            sorted_headers(&header_set)
        )));
    }

    let mut rows = Vec::new();
    let mut errors = Vec::new();

    for (row_number, map) in &table.rows {
        let barcode = first_field(map, MANIFEST_BARCODE_ALIASES).unwrap_or("");
        if barcode.is_empty() {
            continue;
        }
        let qty_str = first_field(map, MANIFEST_QTY_ALIASES).unwrap_or("0");
        let qty = qty_str
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && (1.0..=100_000.0).contains(v))
            .map(|v| v as i32)
            .unwrap_or(0);
        if qty <= 0 {
            errors.push(format!("Fila {row_number}: quantity inválido ({qty_str:?})."));
            continue;
        }
        rows.push(ImportedManifestRow {
            row_number: *row_number,
            barcode_qr: barcode.to_string(),
            quantity: qty,
        });
    }

    Ok(ParsedManifest { rows, errors })
}
