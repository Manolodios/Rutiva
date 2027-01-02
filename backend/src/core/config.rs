//! Application configuration loaded from environment / `.env`.

use std::env;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

const PLACEHOLDER_SECRETS: &[&str] = &[
    "dev-secret-key-change-me-in-production-0000",
    "platform-dev-key-change-me",
];

#[derive(Debug, Clone)]
pub struct Settings {
    pub app_name: String,
    pub environment: String,
    pub debug: bool,
    pub api_v1_prefix: String,

    pub host: String,
    pub port: u16,

    pub database_url: String,
    pub redis_url: String,

    pub secret_key: String,
    pub data_encryption_key: String,
    pub jwt_algorithm: String,
    pub access_token_minutes: i64,
    pub refresh_token_days: i64,
    pub grace_token_days: i64,

    pub platform_api_key: String,
    pub device_ttl_days: i64,
    pub pin_max_attempts: i64,
    pub pin_lockout_minutes: i64,
    pub login_ip_max_attempts: i64,
    pub platform_key_max_attempts: i64,
    pub platform_key_lockout_minutes: i64,
    pub max_timestamp_future_minutes: i64,
    pub max_offline_age_days: i64,
    pub max_implied_speed_kmh: f64,

    pub upload_dir: String,
    pub max_upload_mb: usize,

    pub web_dir: String,
    pub landing_dir: String,
    pub cors_origins: String,

    pub report_timezone: String,

    pub seed_demo_data: bool,
    pub demo_auto_refresh: bool,
    pub demo_read_only: bool,

    // Optional public payment instructions shown in the registration planilla (#/registro).
    pub payment_pago_movil_bank: String,
    pub payment_pago_movil_phone: String,
    pub payment_pago_movil_id: String,
    pub payment_pago_movil_holder: String,

    pub payment_transfer_bank: String,
    pub payment_transfer_account: String,
    pub payment_transfer_id: String,
    pub payment_transfer_holder: String,

    pub payment_binance_pay_id: String,
    pub payment_binance_email: String,
    pub payment_binance_wallet: String,
    pub payment_binance_network: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            app_name: "Rutiva API".to_string(),
            environment: "development".to_string(),
            debug: true,
            api_v1_prefix: "/api/v1".to_string(),
            host: "0.0.0.0".to_string(),
            port: 8000,
            database_url: "postgresql://rutascan:rutascan@localhost:5432/rutascan".to_string(),
            redis_url: "redis://localhost:6379/0".to_string(),
            secret_key: "dev-secret-key-change-me-in-production-0000".to_string(),
            data_encryption_key: String::new(),
            jwt_algorithm: "HS256".to_string(),
            access_token_minutes: 60,
            refresh_token_days: 30,
            grace_token_days: 3,
            platform_api_key: "platform-dev-key-change-me".to_string(),
            device_ttl_days: 14,
            pin_max_attempts: 5,
            pin_lockout_minutes: 15,
            login_ip_max_attempts: 40,
            platform_key_max_attempts: 5,
            platform_key_lockout_minutes: 15,
            max_timestamp_future_minutes: 10,
            max_offline_age_days: 7,
            max_implied_speed_kmh: 200.0,
            upload_dir: "uploads".to_string(),
            max_upload_mb: 12,
            web_dir: String::new(),
            landing_dir: String::new(),
            cors_origins: "*".to_string(),
            report_timezone: "America/Caracas".to_string(),
            seed_demo_data: true,
            demo_auto_refresh: true,
            demo_read_only: false,
            payment_pago_movil_bank: String::new(),
            payment_pago_movil_phone: String::new(),
            payment_pago_movil_id: String::new(),
            payment_pago_movil_holder: String::new(),
            payment_transfer_bank: String::new(),
            payment_transfer_account: String::new(),
            payment_transfer_id: String::new(),
            payment_transfer_holder: String::new(),
            payment_binance_pay_id: String::new(),
            payment_binance_email: String::new(),
            payment_binance_wallet: String::new(),
            payment_binance_network: String::new(),
        }
    }
}

fn env_str(key: &str, default: &str) -> String {
    env::var(key).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string())
}

fn env_str_allow_empty(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}

fn env_bool(key: &str, default: bool) -> bool {
    match env::var(key) {
        Ok(val) => match val.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
        Err(_) => default,
    }
}

fn env_i64(key: &str, default: i64) -> i64 {
    env::var(key)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

fn env_f64(key: &str, default: f64) -> f64 {
    env::var(key)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

fn env_usize(key: &str, default: usize) -> usize {
    env::var(key)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

impl Settings {
    pub fn from_env() -> Result<Self, String> {
        let _ = dotenvy::dotenv();
        let defaults = Self::default();
        let settings = Self {
            app_name: env_str("APP_NAME", &defaults.app_name),
            environment: env_str("ENVIRONMENT", &defaults.environment),
            debug: env_bool("DEBUG", defaults.debug),
            api_v1_prefix: env_str("API_V1_PREFIX", &defaults.api_v1_prefix),
            host: env_str("HOST", &env_str("RUTASCAN_BIND", &defaults.host)),
            port: env_i64("PORT", defaults.port as i64).clamp(1, u16::MAX as i64) as u16,
            database_url: env_str("DATABASE_URL", &defaults.database_url),
            redis_url: env_str("REDIS_URL", &defaults.redis_url),
            secret_key: env_str_allow_empty("SECRET_KEY", &defaults.secret_key),
            data_encryption_key: env_str_allow_empty(
                "DATA_ENCRYPTION_KEY",
                &defaults.data_encryption_key,
            ),
            jwt_algorithm: env_str("JWT_ALGORITHM", &defaults.jwt_algorithm),
            access_token_minutes: env_i64("ACCESS_TOKEN_MINUTES", defaults.access_token_minutes),
            refresh_token_days: env_i64("REFRESH_TOKEN_DAYS", defaults.refresh_token_days),
            grace_token_days: env_i64("GRACE_TOKEN_DAYS", defaults.grace_token_days),
            platform_api_key: env_str_allow_empty("PLATFORM_API_KEY", &defaults.platform_api_key),
            device_ttl_days: env_i64("DEVICE_TTL_DAYS", defaults.device_ttl_days),
            pin_max_attempts: env_i64("PIN_MAX_ATTEMPTS", defaults.pin_max_attempts),
            pin_lockout_minutes: env_i64("PIN_LOCKOUT_MINUTES", defaults.pin_lockout_minutes),
            login_ip_max_attempts: env_i64("LOGIN_IP_MAX_ATTEMPTS", defaults.login_ip_max_attempts),
            platform_key_max_attempts: env_i64(
                "PLATFORM_KEY_MAX_ATTEMPTS",
                defaults.platform_key_max_attempts,
            ),
            platform_key_lockout_minutes: env_i64(
                "PLATFORM_KEY_LOCKOUT_MINUTES",
                defaults.platform_key_lockout_minutes,
            ),
            max_timestamp_future_minutes: env_i64(
                "MAX_TIMESTAMP_FUTURE_MINUTES",
                defaults.max_timestamp_future_minutes,
            ),
            max_offline_age_days: env_i64("MAX_OFFLINE_AGE_DAYS", defaults.max_offline_age_days),
            max_implied_speed_kmh: env_f64("MAX_IMPLIED_SPEED_KMH", defaults.max_implied_speed_kmh),
            upload_dir: env_str("UPLOAD_DIR", &defaults.upload_dir),
            max_upload_mb: env_usize("MAX_UPLOAD_MB", defaults.max_upload_mb),
            web_dir: env_str_allow_empty("WEB_DIR", &defaults.web_dir),
            landing_dir: env_str_allow_empty("LANDING_DIR", &defaults.landing_dir),
            cors_origins: env_str_allow_empty("CORS_ORIGINS", &defaults.cors_origins),
            report_timezone: env_str("REPORT_TIMEZONE", &defaults.report_timezone),
            seed_demo_data: env_bool("SEED_DEMO_DATA", defaults.seed_demo_data),
            demo_auto_refresh: env_bool("DEMO_AUTO_REFRESH", defaults.demo_auto_refresh),
            demo_read_only: env_bool("DEMO_READ_ONLY", defaults.demo_read_only),
            payment_pago_movil_bank: env_str_allow_empty(
                "PAYMENT_PAGO_MOVIL_BANK",
                &defaults.payment_pago_movil_bank,
            ),
            payment_pago_movil_phone: env_str_allow_empty(
                "PAYMENT_PAGO_MOVIL_PHONE",
                &defaults.payment_pago_movil_phone,
            ),
            payment_pago_movil_id: env_str_allow_empty(
                "PAYMENT_PAGO_MOVIL_ID",
                &defaults.payment_pago_movil_id,
            ),
            payment_pago_movil_holder: env_str_allow_empty(
                "PAYMENT_PAGO_MOVIL_HOLDER",
                &defaults.payment_pago_movil_holder,
            ),
            payment_transfer_bank: env_str_allow_empty(
                "PAYMENT_TRANSFER_BANK",
                &defaults.payment_transfer_bank,
            ),
            payment_transfer_account: env_str_allow_empty(
                "PAYMENT_TRANSFER_ACCOUNT",
                &defaults.payment_transfer_account,
            ),
            payment_transfer_id: env_str_allow_empty(
                "PAYMENT_TRANSFER_ID",
                &defaults.payment_transfer_id,
            ),
            payment_transfer_holder: env_str_allow_empty(
                "PAYMENT_TRANSFER_HOLDER",
                &defaults.payment_transfer_holder,
            ),
            payment_binance_pay_id: env_str_allow_empty(
                "PAYMENT_BINANCE_PAY_ID",
                &defaults.payment_binance_pay_id,
            ),
            payment_binance_email: env_str_allow_empty(
                "PAYMENT_BINANCE_EMAIL",
                &defaults.payment_binance_email,
            ),
            payment_binance_wallet: env_str_allow_empty(
                "PAYMENT_BINANCE_WALLET",
                &defaults.payment_binance_wallet,
            ),
            payment_binance_network: env_str_allow_empty(
                "PAYMENT_BINANCE_NETWORK",
                &defaults.payment_binance_network,
            ),
        };
        settings.validate()?;
        Ok(settings)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.is_production() {
            return Ok(());
        }
        let mut weak = Vec::new();
        if self.secret_key.is_empty() || PLACEHOLDER_SECRETS.contains(&self.secret_key.as_str()) {
            weak.push("SECRET_KEY");
        }
        if self.platform_api_key.is_empty()
            || PLACEHOLDER_SECRETS.contains(&self.platform_api_key.as_str())
        {
            weak.push("PLATFORM_API_KEY");
        }
        if !weak.is_empty() {
            return Err(format!(
                "Configuración insegura: en producción no se permite el secreto por defecto de caja. Define una variable de entorno fuerte para: {}.",
                weak.join(", ")
            ));
        }
        Ok(())
    }

    pub fn is_production(&self) -> bool {
        matches!(self.environment.to_ascii_lowercase().as_str(), "production" | "prod")
    }

    pub fn cors_origin_list(&self) -> Vec<String> {
        let trimmed = self.cors_origins.trim();
        if trimmed.is_empty() || trimmed == "*" {
            return vec!["*".to_string()];
        }
        trimmed
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }
}
