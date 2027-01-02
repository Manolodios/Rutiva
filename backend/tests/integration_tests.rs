//! Comprehensive integration & parity test suite for Rutiva Rust backend.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode};
use chrono::{Duration, NaiveDate, Utc};
use http_body_util::BodyExt;
use image::{ImageBuffer, Rgba};
use serde_json::{Value, json};
use tower::ServiceExt;
use uuid::Uuid;

use rutiva_backend::api::deps::client_ip_from_headers;
use rutiva_backend::core::cache::{Cache, redact_url};
use rutiva_backend::core::config::Settings;
use rutiva_backend::core::geo::{
    haversine_m, implied_speed_kmh, local_today, seconds_until_next_midnight, utcnow,
    valid_coordinates,
};
use rutiva_backend::core::security::{
    create_access_token, create_grace_token, create_refresh_token, decode_token, hash_pin,
    verify_pin,
};
use rutiva_backend::db::init_db::{DEMO_LICENSE_KEY, refresh_demo_dates, seed_demo};
use rutiva_backend::db::{DbParam, DbPool, normalize_database_url, schema};
use rutiva_backend::services::reports::sanitize_excel_cell;
use rutiva_backend::services::token_revocation::{is_token_revoked, revoke_token};
use rutiva_backend::{AppState, create_app};

struct TestEnv {
    app: Router,
    state: AppState,
    company_id: Uuid,
    license_key: String,
    admin_id: Uuid,
    driver_id: Uuid,
    truck_id: Uuid,
    product_a_id: Uuid,
    product_c_id: Uuid,
    route_id: Uuid,
    detail_a_id: Uuid,
    detail_c_id: Uuid,
}

async fn make_state(mut settings: Settings) -> AppState {
    settings.database_url = "sqlite::memory:".to_string();
    settings.seed_demo_data = false;
    settings.demo_auto_refresh = false;
    let db = DbPool::connect(&settings.database_url).await.unwrap();
    schema::create_tables(&db).await.unwrap();
    AppState {
        settings: Arc::new(settings),
        db,
        cache: Cache::new_memory(),
    }
}

async fn setup_tenant(settings: Settings) -> TestEnv {
    let state = make_state(settings).await;
    let now = utcnow();
    let today = local_today(&state.settings.report_timezone);

    let company_id = Uuid::new_v4();
    let license_key = "RUTA-TEST-0001".to_string();
    state
        .db
        .execute(
            "INSERT INTO companies (id, name, tax_id, license_key, subscription_status, expiration_date, max_trucks, is_active, created_at, updated_at)
             VALUES ($1, 'Test Co', 'TEST-1', $2, 'ACTIVE', $3, 1, $4, $5, $6)",
            &[
                DbParam::Uuid(company_id),
                DbParam::Text(license_key.clone()),
                DbParam::Date(NaiveDate::from_ymd_opt(2030, 1, 1).unwrap()),
                DbParam::Bool(true),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await
        .unwrap();

    let admin_id = Uuid::new_v4();
    let driver_id = Uuid::new_v4();
    let admin_pin = hash_pin("1234").unwrap();
    let driver_pin = hash_pin("3456").unwrap();

    state
        .db
        .execute(
            "INSERT INTO users (id, company_id, user_cedula, pin_hash, full_name, role, is_active, created_at, updated_at)
             VALUES ($1, $2, 'A-1', $3, 'Admin', 'ADMIN', $4, $5, $6)",
            &[
                DbParam::Uuid(admin_id),
                DbParam::Uuid(company_id),
                DbParam::Text(admin_pin),
                DbParam::Bool(true),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await
        .unwrap();

    state
        .db
        .execute(
            "INSERT INTO users (id, company_id, user_cedula, pin_hash, full_name, role, is_active, created_at, updated_at)
             VALUES ($1, $2, 'D-1', $3, 'Driver', 'DRIVER', $4, $5, $6)",
            &[
                DbParam::Uuid(driver_id),
                DbParam::Uuid(company_id),
                DbParam::Text(driver_pin),
                DbParam::Bool(true),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await
        .unwrap();

    let truck_id = Uuid::new_v4();
    state
        .db
        .execute(
            "INSERT INTO trucks (id, company_id, license_plate, model, assigned_driver_id, is_active, created_at, updated_at)
             VALUES ($1, $2, 'TST-001', 'Test Truck', $3, $4, $5, $6)",
            &[
                DbParam::Uuid(truck_id),
                DbParam::Uuid(company_id),
                DbParam::OptUuid(Some(driver_id)),
                DbParam::Bool(true),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await
        .unwrap();

    let product_a_id = Uuid::new_v4();
    let product_b_id = Uuid::new_v4();
    let product_c_id = Uuid::new_v4();
    for (pid, qr, desc, unit, w) in [
        (product_a_id, "QR-A", "Producto A", "BOX", 1.5),
        (product_b_id, "QR-B", "Producto B (fuera de ruta)", "UNIT", 0.0),
        (product_c_id, "QR-C", "Producto C", "BAG", 2.0),
    ] {
        state
            .db
            .execute(
                "INSERT INTO products (id, company_id, barcode_qr, description, unit, weight, is_active, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                &[
                    DbParam::Uuid(pid),
                    DbParam::Uuid(company_id),
                    DbParam::Text(qr.to_string()),
                    DbParam::Text(desc.to_string()),
                    DbParam::Text(unit.to_string()),
                    DbParam::Decimal(w),
                    DbParam::Bool(true),
                    DbParam::DateTime(now),
                    DbParam::DateTime(now),
                ],
            )
            .await
            .unwrap();
    }

    let route_id = Uuid::new_v4();
    state
        .db
        .execute(
            "INSERT INTO routes (id, company_id, truck_id, route_date, status, created_at, updated_at)
             VALUES ($1, $2, $3, $4, 'PENDING', $5, $6)",
            &[
                DbParam::Uuid(route_id),
                DbParam::Uuid(company_id),
                DbParam::Uuid(truck_id),
                DbParam::Date(today),
                DbParam::DateTime(now),
                DbParam::DateTime(now),
            ],
        )
        .await
        .unwrap();

    let detail_a_id = Uuid::new_v4();
    let detail_c_id = Uuid::new_v4();
    for (did, pid, qty) in [(detail_a_id, product_a_id, 1), (detail_c_id, product_c_id, 2)] {
        state
            .db
            .execute(
                "INSERT INTO route_details (id, company_id, route_id, product_id, assigned_quantity, delivered_quantity, status, return_required, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, 0, 'IN_TRUCK', $6, $7, $8)",
                &[
                    DbParam::Uuid(did),
                    DbParam::Uuid(company_id),
                    DbParam::Uuid(route_id),
                    DbParam::Uuid(pid),
                    DbParam::I32(qty),
                    DbParam::Bool(false),
                    DbParam::DateTime(now),
                    DbParam::DateTime(now),
                ],
            )
            .await
            .unwrap();
    }

    let app = create_app(state.clone());
    TestEnv {
        app,
        state,
        company_id,
        license_key,
        admin_id,
        driver_id,
        truck_id,
        product_a_id,
        product_c_id,
        route_id,
        detail_a_id,
        detail_c_id,
    }
}

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let req = match body {
        Some(val) => {
            builder = builder.header("content-type", "application/json");
            builder.body(Body::from(val.to_string())).unwrap()
        }
        None => builder.body(Body::empty()).unwrap(),
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let resp_headers = resp.headers().clone();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, resp_headers, bytes)
}

fn json_body(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap_or_else(|e| {
        panic!(
            "Invalid JSON ({e}): {}",
            String::from_utf8_lossy(bytes)
        )
    })
}

fn make_png(w: u32, h: u32) -> Vec<u8> {
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(w, h, |x, y| {
        Rgba([(x % 255) as u8, (y % 255) as u8, 120, 255])
    });
    let mut out = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut out);
    img.write_to(&mut cursor, image::ImageFormat::Png).unwrap();
    out
}

fn multipart_body(boundary: &str, fields: &[(&str, &str)], file: (&str, &str, &str, &[u8])) -> Vec<u8> {
    let mut body = Vec::new();
    for (k, v) in fields {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n")
                .as_bytes(),
        );
    }
    let (field_name, filename, ct, bytes) = file;
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{field_name}\"; filename=\"{filename}\"\r\nContent-Type: {ct}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

// ---------------------------------------------------------------------------
// 1. Core utilities, crypto, config, geo, Excel formula neutralization
// ---------------------------------------------------------------------------

#[test]
fn core_crypto_geo_and_config() {
    // PIN hashing
    let h = hash_pin("4829").unwrap();
    assert!(verify_pin("4829", &h));
    assert!(!verify_pin("0000", &h));
    assert!(!verify_pin("4829", "not-a-valid-bcrypt-hash"));
    assert!(hash_pin("123").is_err());

    // JWT lifecycle and bounds
    let settings = Settings::default();
    let uid = Uuid::new_v4();
    let cid = Uuid::new_v4();
    let access = create_access_token(&settings, uid, cid, "ADMIN").unwrap();
    let refresh = create_refresh_token(&settings, uid, cid, "ADMIN").unwrap();
    let (grace, _) = create_grace_token(&settings, cid, "RUTA-1", "Co", 5).unwrap();

    let ac = decode_token(&settings, &access, Some("access")).unwrap();
    let rc = decode_token(&settings, &refresh, Some("refresh")).unwrap();
    let gc = decode_token(&settings, &grace, Some("grace")).unwrap();
    assert!(ac.exp - ac.iat <= 60 * 60);
    assert!(rc.exp - rc.iat <= 30 * 86_400);
    assert_eq!(gc.lic.as_deref(), Some("RUTA-1"));
    assert!(decode_token(&settings, &access, Some("refresh")).is_err());

    // Production refuses default placeholder secrets
    let mut prod = Settings {
        environment: "production".to_string(),
        ..Default::default()
    };
    assert!(prod.validate().is_err());
    prod.secret_key = "s".repeat(64);
    prod.platform_api_key = "p".repeat(64);
    assert!(prod.validate().is_ok());

    // Geo & midnight
    let d = haversine_m(10.3990, -71.4360, 10.4090, -71.4360);
    assert!(d > 1000.0 && d < 1200.0);
    assert!((implied_speed_kmh(1000.0, 36.0) - 100.0).abs() < 0.01);
    assert!(valid_coordinates(10.4, -71.4));
    assert!(!valid_coordinates(95.0, 0.0));
    let secs = seconds_until_next_midnight("America/Caracas", None);
    assert!((1.0..=86_401.0).contains(&secs));

    // Cache URL redaction
    assert_eq!(
        redact_url("redis://user:supersecret@redis.internal:6379/0"),
        "redis://redis.internal:6379/0"
    );

    // URL normalization
    assert_eq!(
        normalize_database_url("postgresql+psycopg2://u:p@host:5432/db"),
        "postgresql://u:p@host:5432/db"
    );
    assert_eq!(
        normalize_database_url("sqlite+pysqlite:///:memory:"),
        "sqlite::memory:"
    );

    // Excel formula neutralization
    assert_eq!(sanitize_excel_cell("=1+1"), "'=1+1");
    assert_eq!(sanitize_excel_cell("+CMD"), "'+CMD");
    assert_eq!(sanitize_excel_cell("-2+3"), "'-2+3");
    assert_eq!(sanitize_excel_cell("@SUM(A1)"), "'@SUM(A1)");
    assert_eq!(sanitize_excel_cell("Producto A"), "Producto A");

    // Client IP extraction (proxy-appended rightmost hop)
    let mut h = HeaderMap::new();
    h.insert(
        "x-forwarded-for",
        HeaderValue::from_static("190.1.2.3, 10.0.0.1"),
    );
    assert_eq!(client_ip_from_headers(&h, None), "10.0.0.1");
}

// ---------------------------------------------------------------------------
// 2. Web routes, static files, CSP, Cache-Control, Health
// ---------------------------------------------------------------------------

#[tokio::test]
async fn web_routes_csp_cache_and_health() {
    let mut settings = Settings::default();
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    settings.web_dir = repo_root.join("web").to_string_lossy().to_string();
    settings.landing_dir = repo_root.join("landing").to_string_lossy().to_string();

    let state = make_state(settings).await;
    let app = create_app(state);

    // Health GET + HEAD
    let (st, _, body) = send(&app, Method::GET, "/health", &[], None).await;
    assert_eq!(st, StatusCode::OK);
    let hj = json_body(&body);
    assert_eq!(hj["status"], "ok");
    assert_eq!(hj["database"], "up");

    let (st, _, _) = send(&app, Method::HEAD, "/health", &[], None).await;
    assert_eq!(st, StatusCode::OK);

    // Root serves landing
    let (st, headers, body) = send(&app, Method::GET, "/", &[], None).await;
    assert_eq!(st, StatusCode::OK);
    let html = String::from_utf8_lossy(&body);
    assert!(html.contains("/_next/static/"));
    assert!(!html.contains("/app/assets/"));
    assert_eq!(headers.get("cache-control").unwrap(), "no-cache");

    // CSP checks
    let csp = headers
        .get("content-security-policy")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(csp.contains("https://*.tile.openstreetmap.org"));
    assert!(csp.contains("frame-src https://www.openstreetmap.org"));
    assert!(!csp.contains("unpkg.com"));
    assert!(!csp.contains("'unsafe-eval'"));

    // Panel under /app/ and redirect on /app
    let (st, headers, _) = send(&app, Method::GET, "/app", &[], None).await;
    assert!(st == StatusCode::TEMPORARY_REDIRECT || st == StatusCode::PERMANENT_REDIRECT);
    assert!(headers.get("location").unwrap().to_str().unwrap().ends_with("/app/"));

    let (st, headers, body) = send(&app, Method::GET, "/app/", &[], None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(headers.get("cache-control").unwrap(), "no-cache");
    let panel_html = String::from_utf8_lossy(&body);
    assert!(panel_html.contains("/app/assets/"));
    assert!(panel_html.contains("<div id=\"root\">"));

    // Legal + robots + sitemap
    let (st, _, body) = send(&app, Method::GET, "/robots.txt", &[], None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(String::from_utf8_lossy(&body).contains("Disallow: /app/"));

    let (st, _, body) = send(&app, Method::GET, "/sitemap.xml", &[], None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(String::from_utf8_lossy(&body).contains("<urlset"));
}

// ---------------------------------------------------------------------------
// 3. Auth, change-pin, durable token revocation, brute-force lockout
// ---------------------------------------------------------------------------

#[tokio::test]
async fn auth_login_change_pin_and_durable_revocation() {
    let env = setup_tenant(Settings::default()).await;

    // Login success
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/auth/login",
        &[],
        Some(json!({"cedula": "A-1", "pin": "1234"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let pair = json_body(&body);
    let access = pair["access_token"].as_str().unwrap().to_string();
    let refresh = pair["refresh_token"].as_str().unwrap().to_string();
    let auth_header = format!("Bearer {access}");

    // /auth/me
    let (st, _, body) = send(&env.app, Method::GET, "/auth/me", &[("authorization", &auth_header)], None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["user"]["user_cedula"], "A-1");

    // Wrong current PIN -> 400 INVALID_CURRENT_PIN (not 401!)
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/auth/change-pin",
        &[("authorization", &auth_header)],
        Some(json!({"current_pin": "0000", "new_pin": "5678"})),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["code"], "INVALID_CURRENT_PIN");

    // Same PIN -> 400 PIN_UNCHANGED
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/auth/change-pin",
        &[("authorization", &auth_header)],
        Some(json!({"current_pin": "1234", "new_pin": "1234"})),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["code"], "PIN_UNCHANGED");

    // Valid PIN change -> 200
    let (st, _, _) = send(
        &env.app,
        Method::POST,
        "/auth/change-pin",
        &[("authorization", &auth_header)],
        Some(json!({"current_pin": "1234", "new_pin": "5678"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Refresh rotation + durable revocation across cache clear
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/auth/refresh",
        &[],
        Some(json!({"refresh_token": refresh})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let pair2 = json_body(&body);
    let access2 = pair2["access_token"].as_str().unwrap().to_string();
    let refresh2 = pair2["refresh_token"].as_str().unwrap().to_string();

    env.state.cache.clear_memory().await;

    // Old rotated refresh token must still be rejected from DB!
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/auth/refresh",
        &[],
        Some(json!({"refresh_token": refresh})),
    )
    .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    assert_eq!(json_body(&body)["code"], "TOKEN_REVOKED");

    // Logout revokes both access2 and refresh2 durably
    let auth2 = format!("Bearer {access2}");
    let (st, _, _) = send(
        &env.app,
        Method::POST,
        "/auth/logout",
        &[("authorization", &auth2)],
        Some(json!({"refresh_token": refresh2})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    env.state.cache.clear_memory().await;

    let (st, _, _) = send(&env.app, Method::GET, "/auth/me", &[("authorization", &auth2)], None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _, _) = send(
        &env.app,
        Method::POST,
        "/auth/refresh",
        &[],
        Some(json!({"refresh_token": refresh2})),
    )
    .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);

    // Direct durable revocation helper tests
    let future = utcnow() + Duration::minutes(30);
    revoke_token(&env.state.db, &env.state.cache, Some("jti-idemp"), Some(future))
        .await
        .unwrap();
    revoke_token(&env.state.db, &env.state.cache, Some("jti-idemp"), Some(future))
        .await
        .unwrap();
    env.state.cache.clear_memory().await;
    assert!(is_token_revoked(&env.state.db, &env.state.cache, Some("jti-idemp")).await.unwrap());
    assert!(!is_token_revoked(&env.state.db, &env.state.cache, None).await.unwrap());

    // Brute force PIN lockout (5 fails -> 6th returns 429 PIN_LOCKOUT)
    for _ in 0..5 {
        let (st, _, _) = send(
            &env.app,
            Method::POST,
            "/auth/login",
            &[],
            Some(json!({"cedula": "D-1", "pin": "9999"})),
        )
        .await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);
    }
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/auth/login",
        &[],
        Some(json!({"cedula": "D-1", "pin": "3456"})),
    )
    .await;
    assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(json_body(&body)["code"], "PIN_LOCKOUT");
}

// ---------------------------------------------------------------------------
// 4. Demo read-only protection & demo seed + date refresh
// ---------------------------------------------------------------------------

#[tokio::test]
async fn demo_read_only_and_seed_refresh() {
    let settings = Settings {
        demo_read_only: true,
        ..Default::default()
    };
    let state = make_state(settings).await;

    assert!(seed_demo(&state.db, &state.settings.report_timezone).await.unwrap());
    // Idempotent second call
    assert!(!seed_demo(&state.db, &state.settings.report_timezone).await.unwrap());

    let app = create_app(state.clone());

    // Login as demo admin
    let (st, _, body) = send(
        &app,
        Method::POST,
        "/auth/login",
        &[],
        Some(json!({"cedula": "13598742", "pin": "1234"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let token = json_body(&body)["access_token"].as_str().unwrap().to_string();
    let auth = format!("Bearer {token}");

    // Read allowed
    let (st, _, _) = send(&app, Method::GET, "/auth/me", &[("authorization", &auth)], None).await;
    assert_eq!(st, StatusCode::OK);

    // Write blocked with 403 DEMO_READ_ONLY
    let (st, _, body) = send(
        &app,
        Method::POST,
        "/auth/change-pin",
        &[("authorization", &auth)],
        Some(json!({"current_pin": "1234", "new_pin": "5678"})),
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    assert_eq!(json_body(&body)["code"], "DEMO_READ_ONLY");

    // Logout is exempt from demo read-only
    let (st, _, _) = send(
        &app,
        Method::POST,
        "/auth/logout",
        &[("authorization", &auth)],
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Demo refresh forward by 5 days succeeds without UNIQUE collision
    let target = local_today(&state.settings.report_timezone) + Duration::days(5);
    let moved = refresh_demo_dates(&state.db, &state.settings.report_timezone, Some(target))
        .await
        .unwrap();
    assert_eq!(moved, 5);
    assert_eq!(
        DEMO_LICENSE_KEY,
        "RUTA-4F7Q-2MX9-BN38"
    );
}

// ---------------------------------------------------------------------------
// 5. License guard, device limit, scans, batch sync, PoD storage
// ---------------------------------------------------------------------------

#[tokio::test]
async fn mobile_license_scans_batch_and_pod() {
    let env = setup_tenant(Settings::default()).await;
    let driver_token =
        create_access_token(&env.state.settings, env.driver_id, env.company_id, "DRIVER").unwrap();
    let admin_token =
        create_access_token(&env.state.settings, env.admin_id, env.company_id, "ADMIN").unwrap();
    let d_auth = format!("Bearer {driver_token}");
    let a_auth = format!("Bearer {admin_token}");

    // Missing headers -> 400
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/mobile/routes/today",
        &[("authorization", &d_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["code"], "MISSING_LICENSE_HEADERS");

    // Invalid license -> 402
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/mobile/routes/today",
        &[
            ("authorization", &d_auth),
            ("X-License-Key", "RUTA-NOPE-0000"),
            ("X-Device-UUID", "DEV-1"),
        ],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::PAYMENT_REQUIRED);
    assert_eq!(json_body(&body)["code"], "INVALID_LICENSE_KEY");

    // Valid device 1 registers (max_trucks = 1)
    let mob_headers = [
        ("authorization", d_auth.as_str()),
        ("X-License-Key", env.license_key.as_str()),
        ("X-Device-UUID", "DEV-1"),
    ];
    let (st, _, body) = send(&env.app, Method::GET, "/api/v1/mobile/routes/today", &mob_headers, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["counts"]["assigned_units"], 3);

    // Second device exceeds max_trucks -> 403 DEVICE_LIMIT_REACHED
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/mobile/routes/today",
        &[
            ("authorization", d_auth.as_str()),
            ("X-License-Key", env.license_key.as_str()),
            ("X-Device-UUID", "DEV-2"),
        ],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    assert_eq!(json_body(&body)["code"], "DEVICE_LIMIT_REACHED");

    // Mock GPS rejected with 422 + security event persisted
    let now_iso = Utc::now().to_rfc3339();
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/mobile/deliveries/scan",
        &mob_headers,
        Some(json!({
            "scan_uuid": "mock-scan-0001",
            "qr_code": "QR-A",
            "action": "DELIVER",
            "latitude": 10.399,
            "longitude": -71.436,
            "is_mocked_location": true,
            "scan_timestamp_utc": now_iso,
        })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(&body)["code"], "MOCK_LOCATION_DETECTED");

    // Verify MOCK_GPS security event survived savepoint rollback
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/security-events?event_type=MOCK_GPS",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body).as_array().unwrap().len(), 1);

    // Upload PoD photo (2400x1800 PNG -> compressed JPEG <= 1600px) & signature (PNG)
    let boundary = "----RutivaTestBoundary";
    let photo_payload = multipart_body(
        boundary,
        &[("kind", "photo")],
        ("file", "photo.png", "image/png", &make_png(2000, 1200)),
    );
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/mobile/pod")
        .header("authorization", d_auth.as_str())
        .header("X-License-Key", env.license_key.as_str())
        .header("X-Device-UUID", "DEV-1")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(photo_payload))
        .unwrap();
    let resp = env.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let pod_json = json_body(&resp.into_body().collect().await.unwrap().to_bytes());
    let photo_url = pod_json["url"].as_str().unwrap().to_string();
    assert!(photo_url.starts_with("/api/v1/pod/"));

    // Serve PoD image with private cache-control & ETag
    let (st, headers, img_bytes) = send(&env.app, Method::GET, &photo_url, &[], None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(headers.get("content-type").unwrap(), "image/jpeg");
    assert_eq!(
        headers.get("cache-control").unwrap(),
        "private, max-age=86400"
    );
    assert!(headers.contains_key("etag"));
    let decoded = image::load_from_memory(&img_bytes).unwrap();
    assert!(decoded.width().max(decoded.height()) <= 1600);

    // Atomic batch sync with mixed valid, already-delivered, mismatch, unknown, and in-batch duplicate
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/mobile/deliveries/sync-batch",
        &mob_headers,
        Some(json!({
            "items": [
                {
                    "scan_uuid": "batch-ok-0001",
                    "qr_code": "QR-A",
                    "action": "DELIVER",
                    "latitude": 10.399,
                    "longitude": -71.436,
                    "scan_timestamp_utc": now_iso,
                },
                {
                    "scan_uuid": "batch-again-01",
                    "qr_code": "QR-A",
                    "action": "DELIVER",
                    "latitude": 10.399,
                    "longitude": -71.436,
                    "scan_timestamp_utc": now_iso,
                },
                {
                    "scan_uuid": "batch-mism-001",
                    "qr_code": "QR-B",
                    "action": "DELIVER",
                    "latitude": 10.399,
                    "longitude": -71.436,
                    "scan_timestamp_utc": now_iso,
                },
                {
                    "scan_uuid": "batch-unkn-001",
                    "qr_code": "NO-EXISTE",
                    "action": "DELIVER",
                    "latitude": 10.399,
                    "longitude": -71.436,
                    "scan_timestamp_utc": now_iso,
                },
                {
                    "scan_uuid": "batch-ok-0001",
                    "qr_code": "QR-A",
                    "action": "DELIVER",
                    "latitude": 10.399,
                    "longitude": -71.436,
                    "scan_timestamp_utc": now_iso,
                }
            ]
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let batch = json_body(&body);
    assert_eq!(batch["received"], 5);
    assert_eq!(batch["accepted"], 1);
    assert_eq!(batch["rejected"], 3);
    assert_eq!(batch["duplicates"], 1);

    // Attach PoD to batch-ok-0001 (own company OK, external rejected, wrong kind rejected)
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/mobile/deliveries/pod-attach",
        &mob_headers,
        Some(json!({
            "scan_uuid": "batch-ok-0001",
            "pod_photo_url": photo_url,
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["code"], "POD_ATTACHED");

    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/mobile/deliveries/pod-attach",
        &mob_headers,
        Some(json!({
            "scan_uuid": "batch-ok-0001",
            "pod_signature_url": photo_url, // wrong kind!
        })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(&body)["code"], "INVALID_POD_URL");

    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/mobile/deliveries/pod-attach",
        &mob_headers,
        Some(json!({
            "scan_uuid": "batch-ok-0001",
            "pod_photo_url": "https://evil.example/a.jpg",
        })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(&body)["code"], "INVALID_POD_URL");

    // Multi-unit completion on QR-C (assigned=2 -> 2 DELIVER scans -> route_completed=true)
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/mobile/deliveries/scan",
        &mob_headers,
        Some(json!({
            "scan_uuid": "multi-c-00001",
            "qr_code": "QR-C",
            "action": "DELIVER",
            "latitude": 10.399,
            "longitude": -71.436,
            "scan_timestamp_utc": now_iso,
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["detail_status"], "IN_TRUCK");
    assert_eq!(json_body(&body)["route_completed"], false);

    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/mobile/deliveries/scan",
        &mob_headers,
        Some(json!({
            "scan_uuid": "multi-c-00002",
            "qr_code": "QR-C",
            "action": "DELIVER",
            "latitude": 10.399,
            "longitude": -71.436,
            "scan_timestamp_utc": now_iso,
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["detail_status"], "DELIVERED");
    assert_eq!(json_body(&body)["route_completed"], true);

    // Admin route detail exposes PoD evidence
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        &format!("/api/v1/admin/routes/{}", env.route_id),
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let rfull = json_body(&body);
    let det_a = rfull["details"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == env.detail_a_id.to_string())
        .unwrap();
    assert_eq!(det_a["pod_photo_url"], photo_url);
    assert_eq!(env.detail_c_id.to_string().len(), 36);
}

// ---------------------------------------------------------------------------
// 6. Admin CRUD, Dashboard, Driver Portal, Reports (XLSX/PDF), QR, Platform
// ---------------------------------------------------------------------------

#[tokio::test]
async fn admin_driver_reports_qr_and_platform() {
    let env = setup_tenant(Settings::default()).await;
    let admin_token =
        create_access_token(&env.state.settings, env.admin_id, env.company_id, "ADMIN").unwrap();
    let driver_token =
        create_access_token(&env.state.settings, env.driver_id, env.company_id, "DRIVER").unwrap();
    let a_auth = format!("Bearer {admin_token}");
    let d_auth = format!("Bearer {driver_token}");

    // Dashboard summary
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/dashboard/summary",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let sum = json_body(&body);
    assert_eq!(sum["setup"]["complete"], true);
    assert_eq!(sum["hourly"].as_array().unwrap().len(), 24);
    assert_eq!(sum["weekly"].as_array().unwrap().len(), 7);

    // Driver portal
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/driver/today",
        &[("authorization", &d_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let dt = json_body(&body);
    assert_eq!(dt["pending"]["lines"], 2);
    assert_eq!(dt["pending"]["units"], 3);

    // Admin forbidden on driver portal
    let (st, _, _) = send(
        &env.app,
        Method::GET,
        "/api/v1/driver/today",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Driver history + route detail
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/driver/history?days=7",
        &[("authorization", &d_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["totals"]["routes"], 1);

    let (st, _, _) = send(
        &env.app,
        Method::GET,
        &format!("/api/v1/driver/routes/{}", env.route_id),
        &[("authorization", &d_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Reports XLSX (ZIP magic PK\x03\x04) & PDF (%PDF-1.4)
    let (st, headers, xlsx_bytes) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/reports/deliveries.xlsx",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        headers
            .get("content-type")
            .unwrap()
            .to_str()
            .unwrap()
            .contains("spreadsheetml")
    );
    assert!(xlsx_bytes.starts_with(b"PK\x03\x04"));

    let (st, headers, pdf_bytes) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/reports/deliveries.pdf",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(headers.get("content-type").unwrap(), "application/pdf");
    assert!(pdf_bytes.starts_with(b"%PDF-1.4"));

    // QR PNG + QR Sheet PDF
    let (st, _, png_bytes) = send(
        &env.app,
        Method::GET,
        &format!("/api/v1/admin/products/{}/qr.png", env.product_a_id),
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(png_bytes.starts_with(&[0x89, b'P', b'N', b'G']));

    let (st, _, qr_pdf) = send(
        &env.app,
        Method::GET,
        &format!(
            "/api/v1/admin/products/qr-sheet.pdf?batch_route_id={}",
            env.route_id
        ),
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(qr_pdf.starts_with(b"%PDF-1.4"));

    // Admin route date range inversion -> 422 INVALID_DATE_RANGE
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/routes?date_from=2026-12-20&date_to=2026-12-10",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(&body)["code"], "INVALID_DATE_RANGE");

    // Admin trucks PATCH explicit null unassigns driver
    let (st, _, body) = send(
        &env.app,
        Method::PATCH,
        &format!("/api/v1/admin/trucks/{}", env.truck_id),
        &[("authorization", &a_auth)],
        Some(json!({"assigned_driver_id": null})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(json_body(&body)["assigned_driver"].is_null());

    // Admin product update
    let (st, _, body) = send(
        &env.app,
        Method::PATCH,
        &format!("/api/v1/admin/products/{}", env.product_c_id),
        &[("authorization", &a_auth)],
        Some(json!({"description": "Producto C Actualizado"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["description"], "Producto C Actualizado");

    // Platform API: create company, list, suspend license -> admin dashboard returns 402 while /license still returns 200
    let pkey = env.state.settings.platform_api_key.as_str();
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/platform/companies",
        &[("X-Platform-Key", pkey)],
        Some(json!({
            "name": "Nueva Empresa CA",
            "tax_id": "J-99999999-9",
            "max_trucks": 5,
            "expiration_date": "2030-01-01",
            "admin_cedula": "99887766",
            "admin_full_name": "Nuevo Admin",
            "admin_pin": "1111"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert!(json_body(&body)["license_key"].as_str().unwrap().starts_with("RUTA-"));

    // Suspend Test Co
    let (st, _, _) = send(
        &env.app,
        Method::PATCH,
        &format!("/api/v1/platform/companies/{}/license", env.company_id),
        &[("X-Platform-Key", pkey)],
        Some(json!({"subscription_status": "SUSPENDED"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Operational admin panel blocked (402), license screen still allowed (200)
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/dashboard/summary",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::PAYMENT_REQUIRED);
    assert_eq!(json_body(&body)["code"], "SUBSCRIPTION_SUSPENDED");

    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/license",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["subscription_status"], "SUSPENDED");

    // Platform key brute-force lockout (5 bad attempts from same IP -> 429 RATE_LIMIT)
    for _ in 0..5 {
        let (st, _, _) = send(
            &env.app,
            Method::GET,
            "/api/v1/platform/companies",
            &[("X-Platform-Key", "bad-key"), ("x-forwarded-for", "203.0.113.9")],
            None,
        )
        .await;
        assert_eq!(st, StatusCode::FORBIDDEN);
    }
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/platform/companies",
        &[("X-Platform-Key", pkey), ("x-forwarded-for", "203.0.113.9")],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(json_body(&body)["code"], "RATE_LIMIT");
}

// ---------------------------------------------------------------------------
// 7. QA Regression Tests (Legacy SQLite, 3-slash URLs, 422 JSON, Float & Race)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn qa_legacy_sqlite_migration_and_three_slash_path() {
    // 1. Verify 3-slash absolute SQLite path works (Bug #3)
    let tmp_path = std::env::temp_dir().join(format!("rutiva_qa_{}.db", Uuid::new_v4()));
    let url = format!("sqlite:///{}", tmp_path.to_string_lossy().trim_start_matches('/'));
    let db = DbPool::connect(&url).await.unwrap();
    schema::create_tables(&db).await.unwrap();
    assert!(tmp_path.is_file());

    // 2. Insert legacy Python/SQLAlchemy rows with 32-char unhyphenated hex UUIDs
    //    and space-separated timestamps (Bug #1)
    let company_uuid = Uuid::new_v4();
    let user_uuid = Uuid::new_v4();
    let event_uuid = Uuid::new_v4();
    let company_hex = company_uuid.simple().to_string();
    let user_hex = user_uuid.simple().to_string();
    let event_hex = event_uuid.simple().to_string();
    let pin_hash = hash_pin("1234").unwrap();

    db.execute(
        "INSERT INTO companies (id, name, tax_id, license_key, subscription_status, expiration_date, max_trucks, is_active, created_at, updated_at)
         VALUES ($1, 'Legacy Co', 'LEG-1', 'RUTA-LEG-0001', 'ACTIVE', '2030-12-31', 5, 1, '2026-01-15 10:20:30.123456', '2026-01-15 10:20:30.123456')",
        &[DbParam::Text(company_hex.clone())],
    )
    .await
    .unwrap();

    db.execute(
        "INSERT INTO users (id, company_id, user_cedula, pin_hash, full_name, role, is_active, created_at, updated_at)
         VALUES ($1, $2, 'LEG-ADMIN', $3, 'Legacy Admin', 'ADMIN', 1, '2026-01-15 10:20:30.123456', '2026-01-15 10:20:30.123456')",
        &[
            DbParam::Text(user_hex.clone()),
            DbParam::Text(company_hex.clone()),
            DbParam::Text(pin_hash),
        ],
    )
    .await
    .unwrap();

    db.execute(
        "INSERT INTO security_events (id, company_id, user_id, event_type, created_at, updated_at)
         VALUES ($1, $2, $3, 'MOCK_GPS', '2026-06-01 12:00:00.000000', '2026-06-01 12:00:00.000000')",
        &[
            DbParam::Text(event_hex),
            DbParam::Text(company_hex),
            DbParam::Text(user_hex),
        ],
    )
    .await
    .unwrap();

    // Re-running schema::create_tables triggers idempotent legacy SQLite normalization
    schema::create_tables(&db).await.unwrap();

    let settings = Settings {
        database_url: url,
        ..Default::default()
    };
    let state = AppState {
        settings: Arc::new(settings),
        db: db.clone(),
        cache: Cache::new_memory(),
    };
    let app = create_app(state);

    // Login & /auth/me must find the migrated user by canonical hyphenated UUID
    let (st, _, body) = send(
        &app,
        Method::POST,
        "/auth/login",
        &[],
        Some(json!({"cedula": "LEG-ADMIN", "pin": "1234"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let token = json_body(&body)["access_token"].as_str().unwrap().to_string();
    let auth = format!("Bearer {token}");

    let (st, _, body) = send(&app, Method::GET, "/auth/me", &[("authorization", &auth)], None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["user"]["id"], user_uuid.to_string());

    // Naive ISO date_from on security-events must work and return the migrated event (Bug #9)
    let (st, _, body) = send(
        &app,
        Method::GET,
        "/api/v1/admin/security-events?date_from=2026-06-01T00:00:00",
        &[("authorization", &auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body).as_array().unwrap().len(), 1);

    drop(db);
    let _ = std::fs::remove_file(&tmp_path);
    let _ = std::fs::remove_file(format!("{}-wal", tmp_path.to_string_lossy()));
    let _ = std::fs::remove_file(format!("{}-shm", tmp_path.to_string_lossy()));
}

#[tokio::test]
async fn qa_validation_422_float_guard_and_concurrent_device_register() {
    let env = setup_tenant(Settings::default()).await;

    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/auth/login",
        &[],
        Some(json!({"cedula": "A-1", "pin": "1234"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let a_auth = format!("Bearer {}", json_body(&body)["access_token"].as_str().unwrap());

    // 1. Invalid path UUID returns 422 JSON VALIDATION_ERROR (not plain-text 400) (Bug #9)
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/routes/not-a-uuid",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(&body)["code"], "VALIDATION_ERROR");

    // 2. Invalid query param returns 422 JSON VALIDATION_ERROR (Bug #9)
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/dashboard/summary?day=invalid-date",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json_body(&body)["code"], "VALIDATION_ERROR");

    // 3. import_manifest rejects "inf" and "1e20" without saturating to i32::MAX (Bug #12)
    let boundary = "----rutivaTestBoundary";
    let csv = b"barcode_qr,quantity\nQR-A,inf\nQR-C,1e20\n";
    let mp = multipart_body(boundary, &[], ("file", "manifest.csv", "text/csv", csv));
    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/v1/admin/routes/{}/details/import", env.route_id))
        .header("authorization", &a_auth)
        .header("content-type", format!("multipart/form-data; boundary={boundary}"))
        .body(Body::from(mp))
        .unwrap();
    let resp = env.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(json_body(&body)["code"], "IMPORT_EMPTY");

    // 4. Concurrent register_device on same device_uuid must never return 500 (Bug #6)
    let company = rutiva_backend::services::licensing::get_company_by_id(&env.state.db, env.company_id)
        .await
        .unwrap()
        .unwrap();
    let mut join_set = tokio::task::JoinSet::new();
    for _ in 0..5 {
        let db = env.state.db.clone();
        let settings = env.state.settings.clone();
        let comp = company.clone();
        let uid = env.driver_id;
        join_set.spawn(async move {
            rutiva_backend::services::licensing::register_device(
                &db,
                &settings,
                &comp,
                "concurrent-dev-001",
                Some(uid),
                Some("android"),
                Some("1.0.2"),
                false,
            )
            .await
        });
    }
    while let Some(joined) = join_set.join_next().await {
        let res = joined.unwrap();
        assert!(res.is_ok(), "concurrent register_device failed: {res:?}");
    }
}

#[tokio::test]
async fn super_admin_platform_control_center() {
    let env = setup_tenant(Settings::default()).await;
    let pkey = env.state.settings.platform_api_key.as_str();

    // 1. Overview returns totals, 14-day daily activity, top companies, system info
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/platform/overview",
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let ov = json_body(&body);
    assert!(ov["totals"]["companies"].as_i64().unwrap() >= 1);
    assert_eq!(ov["daily_activity"].as_array().unwrap().len(), 14);
    assert_eq!(ov["system"]["database_ok"], true);
    assert_eq!(ov["system"]["database_engine"], "sqlite");

    // 2. Company detail returns users, trucks, devices, routes, security events
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        &format!("/api/v1/platform/companies/{}/detail", env.company_id),
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let detail = json_body(&body);
    assert_eq!(detail["company"]["id"], env.company_id.to_string());
    assert!(detail["users"].as_array().unwrap().len() >= 2);
    assert!(!detail["trucks"].as_array().unwrap().is_empty());

    // 3. Edit company profile (name & max_trucks)
    let (st, _, body) = send(
        &env.app,
        Method::PATCH,
        &format!("/api/v1/platform/companies/{}", env.company_id),
        &[("X-Platform-Key", pkey)],
        Some(json!({"name": "Empresa Actualizada SA", "max_trucks": 15})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["name"], "Empresa Actualizada SA");
    assert_eq!(json_body(&body)["max_trucks"], 15);

    // 4. Rotate license key generates a fresh RUTA-* key
    let old_key = json_body(&body)["license_key"].as_str().unwrap().to_string();
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        &format!("/api/v1/platform/companies/{}/rotate-license", env.company_id),
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let new_key = json_body(&body)["license_key"].as_str().unwrap().to_string();
    assert!(new_key.starts_with("RUTA-"));
    assert_ne!(old_key, new_key);

    // 5. Bulk renew extends expiration forward
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/platform/companies/bulk-renew",
        &[("X-Platform-Key", pkey)],
        Some(json!({"company_ids": [env.company_id], "months": 6})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["updated"], 1);

    // 6. Create user inside company + list global users + update + reset PIN
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        &format!("/api/v1/platform/companies/{}/users", env.company_id),
        &[("X-Platform-Key", pkey)],
        Some(json!({
            "user_cedula": "77889900",
            "full_name": "Bodega SuperAdmin",
            "role": "WAREHOUSE",
            "pin": "4321"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let created_uid = json_body(&body)["id"].as_str().unwrap().to_string();

    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/platform/users?search=Bodega",
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        json_body(&body)
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u["id"] == created_uid)
    );

    let (st, _, body) = send(
        &env.app,
        Method::PATCH,
        &format!("/api/v1/platform/users/{created_uid}"),
        &[("X-Platform-Key", pkey)],
        Some(json!({"full_name": "Bodega Editado", "is_active": false})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(json_body(&body)["full_name"], "Bodega Editado");
    assert_eq!(json_body(&body)["is_active"], false);

    let (st, _, _) = send(
        &env.app,
        Method::POST,
        &format!("/api/v1/platform/users/{created_uid}/reset-pin"),
        &[("X-Platform-Key", pkey)],
        Some(json!({"pin": "9876"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // 7. Impersonate company returns working admin JWT
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        &format!("/api/v1/platform/companies/{}/impersonate", env.company_id),
        &[("X-Platform-Key", pkey)],
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let token = json_body(&body)["access_token"].as_str().unwrap().to_string();
    let auth_header = format!("Bearer {token}");
    let (st, _, _) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/dashboard/summary",
        &[("authorization", &auth_header)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // 8. Global devices list + block/unblock/release
    let company = rutiva_backend::services::licensing::get_company_by_id(&env.state.db, env.company_id)
        .await
        .unwrap()
        .unwrap();
    let dev = rutiva_backend::services::licensing::register_device(
        &env.state.db,
        &env.state.settings,
        &company,
        "plat-dev-123456",
        Some(env.driver_id),
        Some("android"),
        Some("1.1.0"),
        false,
    )
    .await
    .unwrap();

    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/platform/devices?status=active",
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(
        json_body(&body)
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["id"] == dev.id.to_string())
    );

    let (st, _, _) = send(
        &env.app,
        Method::POST,
        &format!(
            "/api/v1/platform/companies/{}/devices/{}/block",
            env.company_id, dev.id
        ),
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, _, _) = send(
        &env.app,
        Method::POST,
        &format!(
            "/api/v1/platform/companies/{}/devices/{}/unblock",
            env.company_id, dev.id
        ),
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, _, _) = send(
        &env.app,
        Method::DELETE,
        &format!(
            "/api/v1/platform/companies/{}/devices/{}",
            env.company_id, dev.id
        ),
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // 9. Global security events + maintenance tools
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/platform/security-events?limit=20",
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(json_body(&body).is_array());

    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/platform/maintenance/purge-revoked-tokens",
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(json_body(&body)["remaining"].is_number());

    let (st, _, _) = send(
        &env.app,
        Method::POST,
        "/api/v1/platform/maintenance/unlock-rate-limit",
        &[("X-Platform-Key", pkey)],
        Some(json!({"scope": "pin-login", "key": "12345678"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
}

#[tokio::test]
async fn bulk_imports_users_trucks_and_excel_manifest() {
    let env = setup_tenant(Settings::default()).await;
    let admin_token =
        create_access_token(&env.state.settings, env.admin_id, env.company_id, "ADMIN").unwrap();
    let a_auth = format!("Bearer {admin_token}");
    let boundary = "----RutivaImportBoundary";

    // 1. Download CSV templates for users, trucks, and manifest
    for (path, expected_header) in [
        ("/api/v1/admin/users/template.csv", "user_cedula,full_name,role,pin"),
        ("/api/v1/admin/trucks/template.csv", "license_plate,model,driver_cedula"),
        ("/api/v1/admin/routes/manifest-template.csv", "barcode_qr,quantity"),
    ] {
        let (st, headers, body) =
            send(&env.app, Method::GET, path, &[("authorization", &a_auth)], None).await;
        assert_eq!(st, StatusCode::OK, "template {path}");
        assert!(
            headers
                .get("content-type")
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("text/csv")
        );
        let text = String::from_utf8(body).unwrap();
        assert!(text.starts_with(expected_header), "template {path}: {text}");
    }

    // 2. Import users via CSV (Spanish aliases + semicolon delimiter + one invalid PIN row)
    let users_csv = "\
cedula;nombre;rol;pin\n\
20000001;Luis Perez;CONDUCTOR;4321\n\
20000002;Ana Gomez;BODEGA;8765\n\
20000003;Pedro Malo;DRIVER;12\n";
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/admin/users/import")
        .header("authorization", a_auth.as_str())
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(multipart_body(
            boundary,
            &[],
            ("file", "usuarios.csv", "text/csv", users_csv.as_bytes()),
        )))
        .unwrap();
    let resp = env.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let u_res = json_body(&resp.into_body().collect().await.unwrap().to_bytes());
    assert_eq!(u_res["total_rows"], 3);
    assert_eq!(u_res["created"], 2);
    assert_eq!(u_res["updated"], 0);
    assert_eq!(u_res["errors"].as_array().unwrap().len(), 1);

    // Re-import existing user without PIN updates name/role without error
    let users_update_csv = "user_cedula,full_name,role,pin\n20000001,Luis Perez Actualizado,DRIVER,\n";
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/admin/users/import")
        .header("authorization", a_auth.as_str())
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(multipart_body(
            boundary,
            &[],
            ("file", "usuarios_upd.csv", "text/csv", users_update_csv.as_bytes()),
        )))
        .unwrap();
    let resp = env.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let u_upd = json_body(&resp.into_body().collect().await.unwrap().to_bytes());
    assert_eq!(u_upd["created"], 0);
    assert_eq!(u_upd["updated"], 1);
    assert!(u_upd["errors"].as_array().unwrap().is_empty());

    // 3. Import trucks via CSV linking imported driver cedula + one invalid driver
    let trucks_csv = "\
placa,modelo,driver_cedula\n\
ab123cd,Chevrolet NHR,20000001\n\
xy987zw,Isuzu NPR,\n\
bad0001,Ford Cargo,99999999\n";
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/admin/trucks/import")
        .header("authorization", a_auth.as_str())
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(multipart_body(
            boundary,
            &[],
            ("file", "camiones.csv", "text/csv", trucks_csv.as_bytes()),
        )))
        .unwrap();
    let resp = env.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let t_res = json_body(&resp.into_body().collect().await.unwrap().to_bytes());
    assert_eq!(t_res["total_rows"], 3);
    assert_eq!(t_res["created"], 2);
    assert_eq!(t_res["updated"], 0);
    assert_eq!(t_res["errors"].as_array().unwrap().len(), 1);

    // Verify truck AB123CD is linked to Luis Perez
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/admin/trucks",
        &[("authorization", &a_auth)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let trucks_list = json_body(&body);
    let truck = trucks_list
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["license_plate"] == "AB123CD")
        .unwrap();
    assert_eq!(truck["assigned_driver"]["user_cedula"], "20000001");
    let truck_id = truck["id"].as_str().unwrap().to_string();

    // 4. Create a PENDING route for the new truck and import manifest from a real .xlsx workbook
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/admin/routes",
        &[("authorization", &a_auth)],
        Some(json!({
            "truck_id": truck_id,
            "route_date": "2026-12-30",
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let route_id = json_body(&body)["id"].as_str().unwrap().to_string();

    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.write_string(0, 0, "codigo").unwrap();
    ws.write_string(0, 1, "cantidad").unwrap();
    ws.write_string(1, 0, "QR-A").unwrap();
    ws.write_number(1, 1, 5.0).unwrap();
    ws.write_string(2, 0, "QR-C").unwrap();
    ws.write_number(2, 1, 3.0).unwrap();
    let xlsx_bytes = wb.save_to_buffer().unwrap();

    let req = Request::builder()
        .method(Method::POST)
        .uri(format!("/api/v1/admin/routes/{route_id}/details/import"))
        .header("authorization", a_auth.as_str())
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(multipart_body(
            boundary,
            &[],
            (
                "file",
                "manifiesto.xlsx",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                &xlsx_bytes,
            ),
        )))
        .unwrap();
    let resp = env.app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let m_res = json_body(&resp.into_body().collect().await.unwrap().to_bytes());
    assert_eq!(m_res["total_rows"], 2);
    assert_eq!(m_res["created"], 2);
    assert_eq!(m_res["updated"], 0);
    assert!(m_res["errors"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn self_service_registration_and_approval_flow() {
    let env = setup_tenant(Settings::default()).await;
    let pkey = env.state.settings.platform_api_key.as_str();

    // 1. Public PAID registration (10 trucks -> $120/month)
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/public/register",
        &[],
        Some(json!({
            "company_name": "Distribuidora Los Andes C.A.",
            "tax_id": "J-40123456-7",
            "contact_name": "María Gómez",
            "contact_email": "maria@losandes.ve",
            "contact_phone": "0412-5551234",
            "admin_cedula": "20456789",
            "admin_pin": "4321",
            "max_trucks": 10,
            "plan_type": "PAID",
            "payment_method": "PAGO_MOVIL",
            "payment_reference": "00998877",
            "notes": "Pago desde Banesco",
            "accepted_terms": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let sub = json_body(&body);
    let req_id = sub["id"].as_str().unwrap().to_string();
    assert_eq!(sub["status"], "PENDING");
    assert_eq!(sub["payment_amount_usd"], 120.0);

    // 2. Duplicate pending RIF rejected with 409
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/public/register",
        &[],
        Some(json!({
            "company_name": "Otra Empresa",
            "tax_id": "j-40123456-7",
            "contact_name": "Pedro",
            "contact_email": "pedro@otra.ve",
            "contact_phone": "0414-1112233",
            "admin_cedula": "20999999",
            "admin_pin": "1234",
            "max_trucks": 2,
            "plan_type": "TRIAL",
            "accepted_terms": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert_eq!(json_body(&body)["code"], "PENDING_TAX_ID_EXISTS");

    // 3. Platform operator lists pending registrations
    let (st, _, body) = send(
        &env.app,
        Method::GET,
        "/api/v1/platform/registrations?status=PENDING",
        &[("X-Platform-Key", pkey)],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let list = json_body(&body);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], req_id);
    assert_eq!(list[0]["payment_reference"], "00998877");

    // 4. Platform operator approves in 1 click -> company + admin user created
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        &format!("/api/v1/platform/registrations/{req_id}/approve"),
        &[("X-Platform-Key", pkey)],
        Some(json!({"days": 30, "review_notes": "Verificado en Banesco"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let created = json_body(&body);
    assert!(created["license_key"].as_str().unwrap().starts_with("RUTA-"));
    assert_eq!(created["max_trucks"], 10);

    // 5. Newly created admin can immediately log in with the PIN chosen in the planilla
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/auth/login",
        &[],
        Some(json!({"cedula": "20456789", "pin": "4321"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let login = json_body(&body);
    assert_eq!(login["user"]["role"], "ADMIN");
    assert_eq!(login["company"]["name"], "Distribuidora Los Andes C.A.");

    // 6. Second request (TRIAL) -> rejected by operator
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        "/api/v1/public/register",
        &[],
        Some(json!({
            "company_name": "Prueba Descartada C.A.",
            "tax_id": "J-50999888-1",
            "contact_name": "Luis Mora",
            "contact_email": "luis@descartada.ve",
            "contact_phone": "0416-7778899",
            "admin_cedula": "21555666",
            "admin_pin": "5678",
            "max_trucks": 1,
            "plan_type": "TRIAL",
            "accepted_terms": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let reject_id = json_body(&body)["id"].as_str().unwrap().to_string();
    assert_eq!(json_body(&body)["payment_amount_usd"], 0.0);

    let (st, _, _) = send(
        &env.app,
        Method::POST,
        &format!("/api/v1/platform/registrations/{reject_id}/reject"),
        &[("X-Platform-Key", pkey)],
        Some(json!({"review_notes": "Datos incompletos"})),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Approving an already rejected request fails with 409
    let (st, _, body) = send(
        &env.app,
        Method::POST,
        &format!("/api/v1/platform/registrations/{reject_id}/approve"),
        &[("X-Platform-Key", pkey)],
        Some(json!({})),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert_eq!(json_body(&body)["code"], "REQUEST_ALREADY_PROCESSED");
}

#[tokio::test]
async fn public_payment_info_reflects_configured_methods() {
    // 1. Default settings: all payment methods are null
    let env_empty = setup_tenant(Settings::default()).await;
    let (st, _, body) = send(
        &env_empty.app,
        Method::GET,
        "/api/v1/public/payment-info",
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let empty = json_body(&body);
    assert!(empty["pago_movil"].is_null());
    assert!(empty["transferencia"].is_null());
    assert!(empty["binance"].is_null());

    // 2. Configured settings: returns only configured methods and non-empty fields
    let mut settings = Settings::default();
    settings.payment_pago_movil_bank = "Banesco (0134)".to_string();
    settings.payment_pago_movil_phone = "0412-1640277".to_string();
    settings.payment_pago_movil_id = "V-12345678".to_string();
    settings.payment_binance_pay_id = "987654321".to_string();

    let env_cfg = setup_tenant(settings).await;
    let (st, _, body) = send(
        &env_cfg.app,
        Method::GET,
        "/api/v1/public/payment-info",
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let cfg = json_body(&body);
    assert_eq!(cfg["pago_movil"]["bank"], "Banesco (0134)");
    assert_eq!(cfg["pago_movil"]["phone"], "0412-1640277");
    assert_eq!(cfg["pago_movil"]["id"], "V-12345678");
    assert!(cfg["pago_movil"].get("holder").is_none());
    assert!(cfg["transferencia"].is_null());
    assert_eq!(cfg["binance"]["pay_id"], "987654321");
}



