//! PIN hashing (bcrypt) and JWT token helpers (access, refresh, grace).

use std::sync::LazyLock;

use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use regex::Regex;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::config::Settings;

static PIN_REGEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}$").unwrap());

#[derive(Debug, thiserror::Error)]
pub enum TokenError {
    #[error("Token expired")]
    Expired,
    #[error("Invalid token")]
    Invalid,
    #[error("Expected {0} token")]
    WrongType(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenClaims {
    pub sub: String,
    pub typ: String,
    pub jti: String,
    pub iat: i64,
    pub exp: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lic: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_trucks: Option<i32>,
}

pub fn is_valid_pin_format(pin: &str) -> bool {
    PIN_REGEX.is_match(pin)
}

pub fn validate_pin_format(pin: &str) -> Result<(), String> {
    if !is_valid_pin_format(pin) {
        return Err("PIN must be exactly 4 digits".to_string());
    }
    Ok(())
}

pub fn hash_pin(pin: &str) -> Result<String, String> {
    validate_pin_format(pin)?;
    bcrypt::hash(pin, bcrypt::DEFAULT_COST).map_err(|e| format!("bcrypt hash error: {e}"))
}

pub fn verify_pin(pin: &str, pin_hash: &str) -> bool {
    if pin.is_empty() || pin_hash.is_empty() {
        return false;
    }
    bcrypt::verify(pin, pin_hash).unwrap_or(false)
}

pub async fn hash_pin_async(pin: String) -> Result<String, String> {
    validate_pin_format(&pin)?;
    tokio::task::spawn_blocking(move || hash_pin(&pin))
        .await
        .map_err(|e| format!("bcrypt task error: {e}"))?
}

pub async fn verify_pin_async(pin: String, pin_hash: String) -> bool {
    if pin.is_empty() || pin_hash.is_empty() {
        return false;
    }
    tokio::task::spawn_blocking(move || verify_pin(&pin, &pin_hash))
        .await
        .unwrap_or(false)
}

fn jwt_algorithm(name: &str) -> Algorithm {
    match name.to_ascii_uppercase().as_str() {
        "HS384" => Algorithm::HS384,
        "HS512" => Algorithm::HS512,
        _ => Algorithm::HS256,
    }
}

fn encode_claims(settings: &Settings, claims: &TokenClaims) -> Result<String, TokenError> {
    let alg = jwt_algorithm(&settings.jwt_algorithm);
    encode(
        &Header::new(alg),
        claims,
        &EncodingKey::from_secret(settings.secret_key.as_bytes()),
    )
    .map_err(|_| TokenError::Invalid)
}

pub fn create_access_token(
    settings: &Settings,
    user_id: Uuid,
    company_id: Uuid,
    role: &str,
) -> Result<String, TokenError> {
    let now = Utc::now();
    let exp = now + Duration::minutes(settings.access_token_minutes);
    let claims = TokenClaims {
        sub: user_id.to_string(),
        typ: "access".to_string(),
        jti: Uuid::new_v4().simple().to_string(),
        iat: now.timestamp(),
        exp: exp.timestamp(),
        cid: Some(company_id.to_string()),
        role: Some(role.to_string()),
        lic: None,
        cname: None,
        max_trucks: None,
    };
    encode_claims(settings, &claims)
}

pub fn create_refresh_token(
    settings: &Settings,
    user_id: Uuid,
    company_id: Uuid,
    role: &str,
) -> Result<String, TokenError> {
    let now = Utc::now();
    let exp = now + Duration::days(settings.refresh_token_days);
    let claims = TokenClaims {
        sub: user_id.to_string(),
        typ: "refresh".to_string(),
        jti: Uuid::new_v4().simple().to_string(),
        iat: now.timestamp(),
        exp: exp.timestamp(),
        cid: Some(company_id.to_string()),
        role: Some(role.to_string()),
        lic: None,
        cname: None,
        max_trucks: None,
    };
    encode_claims(settings, &claims)
}

pub fn create_grace_token(
    settings: &Settings,
    company_id: Uuid,
    license_key: &str,
    company_name: &str,
    max_trucks: i32,
) -> Result<(String, DateTime<Utc>), TokenError> {
    let now = Utc::now();
    let exp = now + Duration::days(settings.grace_token_days);
    let exp_ts = exp.timestamp();
    let claims = TokenClaims {
        sub: company_id.to_string(),
        typ: "grace".to_string(),
        jti: Uuid::new_v4().simple().to_string(),
        iat: now.timestamp(),
        exp: exp_ts,
        cid: None,
        role: None,
        lic: Some(license_key.to_string()),
        cname: Some(company_name.to_string()),
        max_trucks: Some(max_trucks),
    };
    let token = encode_claims(settings, &claims)?;
    let expires_at = DateTime::from_timestamp(exp_ts, 0).unwrap_or(exp);
    Ok((token, expires_at))
}

pub fn decode_token(
    settings: &Settings,
    token: &str,
    expected_type: Option<&str>,
) -> Result<TokenClaims, TokenError> {
    let alg = jwt_algorithm(&settings.jwt_algorithm);
    let mut validation = Validation::new(alg);
    validation.leeway = 30;
    validation.set_required_spec_claims(&["exp", "sub"]);

    let data = decode::<TokenClaims>(
        token,
        &DecodingKey::from_secret(settings.secret_key.as_bytes()),
        &validation,
    )
    .map_err(|e| match e.kind() {
        jsonwebtoken::errors::ErrorKind::ExpiredSignature => TokenError::Expired,
        _ => TokenError::Invalid,
    })?;

    if let Some(expected) = expected_type
        && data.claims.typ != expected
    {
        return Err(TokenError::WrongType(expected.to_string()));
    }
    Ok(data.claims)
}

pub fn token_expiry(claims: &TokenClaims) -> Option<DateTime<Utc>> {
    if claims.exp <= 0 {
        return None;
    }
    DateTime::from_timestamp(claims.exp, 0)
}
