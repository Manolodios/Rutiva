//! Public self-service endpoints (/api/v1/public/*) for prospective clients.

use axum::{Json, Router, extract::State, http::StatusCode, routing::{get, post}};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::api::deps::ClientIp;
use crate::core::geo::utcnow;
use crate::core::security::{hash_pin_async, is_valid_pin_format};
use crate::db::DbParam;
use crate::error::{AppError, JsonBody};

/// Rutiva monthly pricing: $15/truck (min $30/month); 10+ trucks = $12/truck.
pub fn calculate_monthly_usd(max_trucks: i32) -> f64 {
    if max_trucks >= 10 {
        (max_trucks as f64) * 12.0
    } else {
        ((max_trucks as f64) * 15.0).max(30.0)
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/register", post(submit_registration))
        .route("/payment-info", get(get_payment_info))
}

#[derive(Debug, Clone, Serialize)]
pub struct PagoMovilInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holder: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransferInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holder: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BinanceInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pay_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wallet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaymentInfoOut {
    pub pago_movil: Option<PagoMovilInfo>,
    pub transferencia: Option<TransferInfo>,
    pub binance: Option<BinanceInfo>,
}

fn non_empty(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

async fn get_payment_info(State(state): State<AppState>) -> Json<PaymentInfoOut> {
    let s = &state.settings;

    let pm_bank = non_empty(&s.payment_pago_movil_bank);
    let pm_phone = non_empty(&s.payment_pago_movil_phone);
    let pm_id = non_empty(&s.payment_pago_movil_id);
    let pm_holder = non_empty(&s.payment_pago_movil_holder);
    let pago_movil = if pm_bank.is_some() || pm_phone.is_some() || pm_id.is_some() {
        Some(PagoMovilInfo {
            bank: pm_bank,
            phone: pm_phone,
            id: pm_id,
            holder: pm_holder,
        })
    } else {
        None
    };

    let tr_bank = non_empty(&s.payment_transfer_bank);
    let tr_account = non_empty(&s.payment_transfer_account);
    let tr_id = non_empty(&s.payment_transfer_id);
    let tr_holder = non_empty(&s.payment_transfer_holder);
    let transferencia = if tr_bank.is_some() || tr_account.is_some() || tr_id.is_some() {
        Some(TransferInfo {
            bank: tr_bank,
            account: tr_account,
            id: tr_id,
            holder: tr_holder,
        })
    } else {
        None
    };

    let bn_pay_id = non_empty(&s.payment_binance_pay_id);
    let bn_email = non_empty(&s.payment_binance_email);
    let bn_wallet = non_empty(&s.payment_binance_wallet);
    let bn_network = non_empty(&s.payment_binance_network);
    let binance = if bn_pay_id.is_some() || bn_email.is_some() || bn_wallet.is_some() {
        Some(BinanceInfo {
            pay_id: bn_pay_id,
            email: bn_email,
            wallet: bn_wallet,
            network: bn_network,
        })
    } else {
        None
    };

    Json(PaymentInfoOut {
        pago_movil,
        transferencia,
        binance,
    })
}

#[derive(Debug, Clone, Deserialize)]
pub struct RegistrationSubmitRequest {
    pub company_name: String,
    pub tax_id: String,
    pub contact_name: String,
    pub contact_email: String,
    pub contact_phone: String,
    pub admin_cedula: String,
    pub admin_pin: String,
    pub max_trucks: i32,
    /// "TRIAL" (30-day free trial) or "PAID" (monthly payment submitted)
    pub plan_type: String,
    /// Required when plan_type == "PAID": "PAGO_MOVIL", "TRANSFERENCIA", or "BINANCE"
    #[serde(default)]
    pub payment_method: Option<String>,
    /// Required when plan_type == "PAID"
    #[serde(default)]
    pub payment_reference: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    pub accepted_terms: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegistrationSubmittedOut {
    pub id: Uuid,
    pub company_name: String,
    pub tax_id: String,
    pub max_trucks: i32,
    pub plan_type: String,
    pub payment_amount_usd: f64,
    pub status: String,
    pub created_at: DateTime<Utc>,
}

impl RegistrationSubmitRequest {
    fn validate(&self) -> Result<(String, Option<String>, Option<String>), AppError> {
        let company_len = self.company_name.trim().chars().count();
        if !(2..=200).contains(&company_len) {
            return Err(AppError::validation(
                "company_name",
                "La razón social debe tener entre 2 y 200 caracteres",
            ));
        }

        let tax_len = self.tax_id.trim().chars().count();
        if !(3..=50).contains(&tax_len) {
            return Err(AppError::validation(
                "tax_id",
                "El RIF debe tener entre 3 y 50 caracteres",
            ));
        }

        let contact_len = self.contact_name.trim().chars().count();
        if !(3..=200).contains(&contact_len) {
            return Err(AppError::validation(
                "contact_name",
                "El nombre completo debe tener entre 3 y 200 caracteres",
            ));
        }

        let email = self.contact_email.trim();
        if email.len() < 5 || email.len() > 200 || !email.contains('@') || !email.contains('.') {
            return Err(AppError::validation(
                "contact_email",
                "Ingrese un correo electrónico válido",
            ));
        }

        let phone_len = self.contact_phone.trim().chars().count();
        if !(7..=50).contains(&phone_len) {
            return Err(AppError::validation(
                "contact_phone",
                "Ingrese un teléfono o WhatsApp válido",
            ));
        }

        let ced_len = self.admin_cedula.trim().chars().count();
        if !(3..=32).contains(&ced_len) {
            return Err(AppError::validation(
                "admin_cedula",
                "La cédula debe tener entre 3 y 32 caracteres",
            ));
        }

        if !is_valid_pin_format(self.admin_pin.trim()) {
            return Err(AppError::validation(
                "admin_pin",
                "El PIN debe tener exactamente 4 dígitos numéricos",
            ));
        }

        if !(1..=500).contains(&self.max_trucks) {
            return Err(AppError::validation(
                "max_trucks",
                "La cantidad de camiones debe estar entre 1 y 500",
            ));
        }

        if !self.accepted_terms {
            return Err(AppError::validation(
                "accepted_terms",
                "Debe aceptar los Términos de servicio y la Política de privacidad",
            ));
        }

        let plan_type = self.plan_type.trim().to_uppercase();
        if plan_type != "TRIAL" && plan_type != "PAID" {
            return Err(AppError::validation(
                "plan_type",
                "El tipo de plan debe ser TRIAL o PAID",
            ));
        }

        let (payment_method, payment_reference) = if plan_type == "PAID" {
            let method = self
                .payment_method
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_uppercase();
            if !matches!(method.as_str(), "PAGO_MOVIL" | "TRANSFERENCIA" | "BINANCE") {
                return Err(AppError::validation(
                    "payment_method",
                    "Seleccione un método de pago válido (Pago Móvil, Transferencia o Binance)",
                ));
            }
            let reference = self
                .payment_reference
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            if reference.chars().count() < 4 || reference.chars().count() > 120 {
                return Err(AppError::validation(
                    "payment_reference",
                    "Ingrese el número de referencia del pago (mínimo 4 caracteres)",
                ));
            }
            (Some(method), Some(reference))
        } else {
            (None, None)
        };

        if let Some(ref notes) = self.notes
            && notes.chars().count() > 1000
        {
            return Err(AppError::validation(
                "notes",
                "Las notas no pueden superar 1000 caracteres",
            ));
        }

        Ok((plan_type, payment_method, payment_reference))
    }
}

async fn submit_registration(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    JsonBody(payload): JsonBody<RegistrationSubmitRequest>,
) -> Result<(StatusCode, Json<RegistrationSubmittedOut>), AppError> {
    // Rate limit public registration submissions: max 5 per 30 minutes per IP.
    let limit = state
        .cache
        .check_rate_limit("public-register", &ip, 5, 1800)
        .await;
    if !limit.allowed {
        return Err(AppError::too_many_requests(
            "Demasiadas solicitudes desde esta conexión. Intente más tarde.",
            "RATE_LIMIT",
            limit.retry_after,
        ));
    }

    let (plan_type, payment_method, payment_reference) = payload.validate()?;

    let company_name = payload.company_name.trim().to_string();
    let tax_id = payload.tax_id.trim().to_uppercase();
    let contact_name = payload.contact_name.trim().to_string();
    let contact_email = payload.contact_email.trim().to_lowercase();
    let contact_phone = payload.contact_phone.trim().to_string();
    let admin_cedula = payload.admin_cedula.trim().to_string();
    let notes = payload
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    // Check against active companies and existing users.
    if state
        .db
        .fetch_optional(
            "SELECT id FROM companies WHERE LOWER(tax_id) = LOWER($1)",
            &[DbParam::Text(tax_id.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            "Ya existe una empresa registrada con ese RIF.",
            "TAX_ID_EXISTS",
        ));
    }

    if state
        .db
        .fetch_optional(
            "SELECT id FROM users WHERE user_cedula = $1",
            &[DbParam::Text(admin_cedula.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            "Esa cédula ya está registrada en el sistema.",
            "CEDULA_EXISTS",
        ));
    }

    // Check against pending registration requests to avoid duplicates.
    if state
        .db
        .fetch_optional(
            "SELECT id FROM registration_requests WHERE status = 'PENDING' AND LOWER(tax_id) = LOWER($1)",
            &[DbParam::Text(tax_id.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            "Ya existe una solicitud pendiente para ese RIF. Nuestro equipo la revisará pronto.",
            "PENDING_TAX_ID_EXISTS",
        ));
    }

    if state
        .db
        .fetch_optional(
            "SELECT id FROM registration_requests WHERE status = 'PENDING' AND admin_cedula = $1",
            &[DbParam::Text(admin_cedula.clone())],
        )
        .await?
        .is_some()
    {
        return Err(AppError::conflict(
            "Ya existe una solicitud pendiente con esa cédula.",
            "PENDING_CEDULA_EXISTS",
        ));
    }

    let admin_pin_hash = hash_pin_async(payload.admin_pin.trim().to_string())
        .await
        .map_err(|_| AppError::internal("No se pudo procesar el PIN."))?;

    let payment_amount_usd = if plan_type == "PAID" {
        calculate_monthly_usd(payload.max_trucks)
    } else {
        0.0
    };

    let id = Uuid::new_v4();
    let now = utcnow();
    let accepted_ip = if ip.is_empty() { None } else { Some(ip.clone()) };

    state
        .db
        .execute(
            "INSERT INTO registration_requests (
                id, company_name, tax_id, contact_name, contact_email, contact_phone,
                admin_cedula, admin_pin_hash, max_trucks, plan_type,
                payment_method, payment_reference, payment_amount_usd, notes,
                accepted_terms_at, accepted_ip, status,
                review_notes, reviewed_at, created_company_id,
                created_at, updated_at
            ) VALUES (
                $1, $2, $3, $4, $5, $6,
                $7, $8, $9, $10,
                $11, $12, $13, $14,
                $15, $16, $17,
                $18, $19, $20,
                $21, $22
            )",
            &[
                DbParam::Uuid(id),
                DbParam::Text(company_name.clone()),
                DbParam::Text(tax_id.clone()),
                DbParam::Text(contact_name),
                DbParam::Text(contact_email),
                DbParam::Text(contact_phone),
                DbParam::Text(admin_cedula),
                DbParam::Text(admin_pin_hash),
                DbParam::I32(payload.max_trucks),
                DbParam::Text(plan_type.clone()),
                DbParam::OptText(payment_method),
                DbParam::OptText(payment_reference),
                DbParam::F64(payment_amount_usd),
                DbParam::OptText(notes),
                DbParam::DateTime(now),
                DbParam::OptText(accepted_ip),
                DbParam::Text("PENDING".to_string()),
                DbParam::OptText(None),
                DbParam::OptDateTime(None),
                DbParam::OptUuid(None),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await?;

    // Register submission attempt for rate limiting.
    state
        .cache
        .register_failed_attempt("public-register", &ip, 1800)
        .await;

    Ok((
        StatusCode::CREATED,
        Json(RegistrationSubmittedOut {
            id,
            company_name,
            tax_id,
            max_trucks: payload.max_trucks,
            plan_type,
            payment_amount_usd,
            status: "PENDING".to_string(),
            created_at: now,
        }),
    ))
}
