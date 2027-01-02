//! Idempotent DDL creation for both PostgreSQL (matching docs/supabase_schema.sql)
//! and SQLite (local desktop and integration tests).

use crate::db::DbPool;

const POSTGRES_DDL: &[&str] = &[
    r#"CREATE TABLE IF NOT EXISTS companies (
        name VARCHAR(200) NOT NULL,
        tax_id VARCHAR(50) NOT NULL,
        license_key VARCHAR(64) NOT NULL,
        subscription_status VARCHAR(32) NOT NULL,
        expiration_date DATE NOT NULL,
        max_trucks INTEGER NOT NULL,
        is_active BOOLEAN NOT NULL,
        id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        UNIQUE (tax_id)
    )"#,
    "CREATE UNIQUE INDEX IF NOT EXISTS ix_companies_license_key ON companies (license_key)",
    r#"CREATE TABLE IF NOT EXISTS products (
        barcode_qr VARCHAR(255) NOT NULL,
        description VARCHAR(300) NOT NULL,
        unit VARCHAR(20) NOT NULL,
        weight NUMERIC(10, 3) NOT NULL,
        handling_tag VARCHAR(32),
        is_active BOOLEAN NOT NULL,
        id UUID NOT NULL,
        company_id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        CONSTRAINT uq_products_barcode_per_company UNIQUE (company_id, barcode_qr),
        FOREIGN KEY(company_id) REFERENCES companies (id) ON DELETE CASCADE
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_products_barcode_qr ON products (barcode_qr)",
    "CREATE INDEX IF NOT EXISTS ix_products_company_id ON products (company_id)",
    r#"CREATE TABLE IF NOT EXISTS users (
        user_cedula VARCHAR(32) NOT NULL,
        pin_hash VARCHAR(128) NOT NULL,
        full_name VARCHAR(200) NOT NULL,
        role VARCHAR(32) NOT NULL,
        is_active BOOLEAN NOT NULL,
        last_login_at TIMESTAMP WITH TIME ZONE,
        id UUID NOT NULL,
        company_id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        CONSTRAINT uq_users_cedula UNIQUE (user_cedula),
        FOREIGN KEY(company_id) REFERENCES companies (id) ON DELETE CASCADE
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_users_company_id ON users (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_users_user_cedula ON users (user_cedula)",
    "CREATE INDEX IF NOT EXISTS ix_users_role ON users (role)",
    r#"CREATE TABLE IF NOT EXISTS sync_batches (
        user_id UUID NOT NULL,
        device_uuid VARCHAR(64) NOT NULL,
        received_count INTEGER NOT NULL,
        accepted_count INTEGER NOT NULL,
        rejected_count INTEGER NOT NULL,
        duplicate_count INTEGER NOT NULL,
        id UUID NOT NULL,
        company_id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE RESTRICT,
        FOREIGN KEY(company_id) REFERENCES companies (id) ON DELETE CASCADE
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_sync_batches_device_uuid ON sync_batches (device_uuid)",
    "CREATE INDEX IF NOT EXISTS ix_sync_batches_company_id ON sync_batches (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_sync_batches_user_id ON sync_batches (user_id)",
    r#"CREATE TABLE IF NOT EXISTS devices (
        device_uuid VARCHAR(64) NOT NULL,
        user_id UUID,
        platform VARCHAR(32),
        app_version VARCHAR(32),
        first_seen_at TIMESTAMP WITH TIME ZONE,
        last_seen_at TIMESTAMP WITH TIME ZONE,
        is_active BOOLEAN NOT NULL,
        id UUID NOT NULL,
        company_id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        CONSTRAINT uq_devices_uuid_per_company UNIQUE (company_id, device_uuid),
        FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE SET NULL,
        FOREIGN KEY(company_id) REFERENCES companies (id) ON DELETE CASCADE
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_devices_company_id ON devices (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_devices_last_seen_at ON devices (last_seen_at)",
    "CREATE INDEX IF NOT EXISTS ix_devices_device_uuid ON devices (device_uuid)",
    "CREATE INDEX IF NOT EXISTS ix_devices_user_id ON devices (user_id)",
    r#"CREATE TABLE IF NOT EXISTS security_events (
        event_type VARCHAR(32) NOT NULL,
        user_id UUID,
        device_uuid VARCHAR(64),
        latitude DOUBLE PRECISION,
        longitude DOUBLE PRECISION,
        detail JSONB,
        id UUID NOT NULL,
        company_id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        FOREIGN KEY(user_id) REFERENCES users (id) ON DELETE SET NULL,
        FOREIGN KEY(company_id) REFERENCES companies (id) ON DELETE CASCADE
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_security_events_company_id ON security_events (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_security_events_event_type ON security_events (event_type)",
    "CREATE INDEX IF NOT EXISTS ix_security_events_device_uuid ON security_events (device_uuid)",
    "CREATE INDEX IF NOT EXISTS ix_security_events_user_id ON security_events (user_id)",
    r#"CREATE TABLE IF NOT EXISTS trucks (
        license_plate VARCHAR(20) NOT NULL,
        model VARCHAR(100),
        assigned_driver_id UUID,
        is_active BOOLEAN NOT NULL,
        id UUID NOT NULL,
        company_id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        CONSTRAINT uq_trucks_plate_per_company UNIQUE (company_id, license_plate),
        FOREIGN KEY(assigned_driver_id) REFERENCES users (id) ON DELETE SET NULL,
        FOREIGN KEY(company_id) REFERENCES companies (id) ON DELETE CASCADE
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_trucks_assigned_driver_id ON trucks (assigned_driver_id)",
    "CREATE INDEX IF NOT EXISTS ix_trucks_company_id ON trucks (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_trucks_license_plate ON trucks (license_plate)",
    r#"CREATE TABLE IF NOT EXISTS routes (
        truck_id UUID NOT NULL,
        route_date DATE NOT NULL,
        status VARCHAR(32) NOT NULL,
        started_at TIMESTAMP WITH TIME ZONE,
        completed_at TIMESTAMP WITH TIME ZONE,
        notes VARCHAR(500),
        created_by_id UUID,
        id UUID NOT NULL,
        company_id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        CONSTRAINT uq_routes_truck_per_date UNIQUE (truck_id, route_date),
        FOREIGN KEY(truck_id) REFERENCES trucks (id) ON DELETE CASCADE,
        FOREIGN KEY(created_by_id) REFERENCES users (id) ON DELETE SET NULL,
        FOREIGN KEY(company_id) REFERENCES companies (id) ON DELETE CASCADE
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_routes_status ON routes (status)",
    "CREATE INDEX IF NOT EXISTS ix_routes_company_id ON routes (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_routes_truck_id ON routes (truck_id)",
    "CREATE INDEX IF NOT EXISTS ix_routes_route_date ON routes (route_date)",
    "CREATE INDEX IF NOT EXISTS ix_routes_created_by_id ON routes (created_by_id)",
    r#"CREATE TABLE IF NOT EXISTS route_details (
        route_id UUID NOT NULL,
        product_id UUID NOT NULL,
        assigned_quantity INTEGER NOT NULL,
        delivered_quantity INTEGER NOT NULL,
        status VARCHAR(32) NOT NULL,
        return_required BOOLEAN NOT NULL,
        rejection_reason VARCHAR(40),
        destination_label VARCHAR(200),
        destination_lat DOUBLE PRECISION,
        destination_lng DOUBLE PRECISION,
        id UUID NOT NULL,
        company_id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        CONSTRAINT uq_route_details_product UNIQUE (route_id, product_id),
        FOREIGN KEY(route_id) REFERENCES routes (id) ON DELETE CASCADE,
        FOREIGN KEY(product_id) REFERENCES products (id) ON DELETE RESTRICT,
        FOREIGN KEY(company_id) REFERENCES companies (id) ON DELETE CASCADE
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_route_details_product_id ON route_details (product_id)",
    "CREATE INDEX IF NOT EXISTS ix_route_details_status ON route_details (status)",
    "CREATE INDEX IF NOT EXISTS ix_route_details_company_id ON route_details (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_route_details_route_id ON route_details (route_id)",
    r#"CREATE TABLE IF NOT EXISTS delivery_logs (
        route_detail_id UUID NOT NULL,
        driver_id UUID NOT NULL,
        scan_uuid VARCHAR(64) NOT NULL,
        action VARCHAR(32) NOT NULL,
        quantity INTEGER NOT NULL,
        scan_timestamp_utc TIMESTAMP WITH TIME ZONE NOT NULL,
        server_timestamp_utc TIMESTAMP WITH TIME ZONE NOT NULL,
        latitude DOUBLE PRECISION NOT NULL,
        longitude DOUBLE PRECISION NOT NULL,
        gps_accuracy_m DOUBLE PRECISION,
        device_uuid VARCHAR(64) NOT NULL,
        is_mocked_location BOOLEAN NOT NULL,
        synced_with_server BOOLEAN NOT NULL,
        via_offline_batch BOOLEAN NOT NULL,
        flags JSONB,
        pod_signature_url VARCHAR(500),
        pod_photo_url VARCHAR(500),
        rejection_reason VARCHAR(32),
        rejection_notes VARCHAR(500),
        sync_batch_id UUID,
        id UUID NOT NULL,
        company_id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        FOREIGN KEY(route_detail_id) REFERENCES route_details (id) ON DELETE CASCADE,
        FOREIGN KEY(driver_id) REFERENCES users (id) ON DELETE RESTRICT,
        UNIQUE (scan_uuid),
        FOREIGN KEY(sync_batch_id) REFERENCES sync_batches (id) ON DELETE SET NULL,
        FOREIGN KEY(company_id) REFERENCES companies (id) ON DELETE CASCADE
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_company_id ON delivery_logs (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_detail ON delivery_logs (route_detail_id, scan_timestamp_utc)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_driver_id ON delivery_logs (driver_id)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_driver_time ON delivery_logs (driver_id, scan_timestamp_utc)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_route_detail_id ON delivery_logs (route_detail_id)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_device_uuid ON delivery_logs (device_uuid)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_sync_batch_id ON delivery_logs (sync_batch_id)",
    r#"CREATE TABLE IF NOT EXISTS pod_files (
        kind VARCHAR(16) NOT NULL,
        content_type VARCHAR(64) NOT NULL,
        size_bytes INTEGER NOT NULL,
        sha256 VARCHAR(64) NOT NULL,
        data BYTEA NOT NULL,
        id UUID NOT NULL,
        company_id UUID NOT NULL,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        FOREIGN KEY(company_id) REFERENCES companies (id) ON DELETE CASCADE
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_pod_files_company_id ON pod_files (company_id)",
    r#"CREATE TABLE IF NOT EXISTS revoked_tokens (
        jti VARCHAR(64) NOT NULL,
        expires_at TIMESTAMP WITH TIME ZONE NOT NULL,
        revoked_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (jti)
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_revoked_tokens_expires_at ON revoked_tokens (expires_at)",
    r#"CREATE TABLE IF NOT EXISTS registration_requests (
        id UUID NOT NULL,
        company_name VARCHAR(200) NOT NULL,
        tax_id VARCHAR(50) NOT NULL,
        contact_name VARCHAR(200) NOT NULL,
        contact_email VARCHAR(200) NOT NULL,
        contact_phone VARCHAR(50) NOT NULL,
        admin_cedula VARCHAR(32) NOT NULL,
        admin_pin_hash VARCHAR(128) NOT NULL,
        max_trucks INTEGER NOT NULL,
        plan_type VARCHAR(32) NOT NULL,
        payment_method VARCHAR(32),
        payment_reference VARCHAR(120),
        payment_amount_usd DOUBLE PRECISION NOT NULL,
        notes TEXT,
        accepted_terms_at TIMESTAMP WITH TIME ZONE NOT NULL,
        accepted_ip VARCHAR(64),
        status VARCHAR(32) NOT NULL,
        review_notes TEXT,
        reviewed_at TIMESTAMP WITH TIME ZONE,
        created_company_id UUID,
        created_at TIMESTAMP WITH TIME ZONE NOT NULL,
        updated_at TIMESTAMP WITH TIME ZONE NOT NULL,
        PRIMARY KEY (id),
        FOREIGN KEY(created_company_id) REFERENCES companies (id) ON DELETE SET NULL
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_registration_requests_status ON registration_requests (status)",
    "CREATE INDEX IF NOT EXISTS ix_registration_requests_tax_id ON registration_requests (tax_id)",
    "CREATE INDEX IF NOT EXISTS ix_registration_requests_admin_cedula ON registration_requests (admin_cedula)",
];

const SQLITE_DDL: &[&str] = &[
    r#"CREATE TABLE IF NOT EXISTS companies (
        name VARCHAR(200) NOT NULL,
        tax_id VARCHAR(50) NOT NULL UNIQUE,
        license_key VARCHAR(64) NOT NULL,
        subscription_status VARCHAR(32) NOT NULL,
        expiration_date TEXT NOT NULL,
        max_trucks INTEGER NOT NULL,
        is_active INTEGER NOT NULL,
        id TEXT NOT NULL PRIMARY KEY,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )"#,
    "CREATE UNIQUE INDEX IF NOT EXISTS ix_companies_license_key ON companies (license_key)",
    r#"CREATE TABLE IF NOT EXISTS products (
        barcode_qr VARCHAR(255) NOT NULL,
        description VARCHAR(300) NOT NULL,
        unit VARCHAR(20) NOT NULL,
        weight REAL NOT NULL,
        handling_tag VARCHAR(32),
        is_active INTEGER NOT NULL,
        id TEXT NOT NULL PRIMARY KEY,
        company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (company_id, barcode_qr)
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_products_barcode_qr ON products (barcode_qr)",
    "CREATE INDEX IF NOT EXISTS ix_products_company_id ON products (company_id)",
    r#"CREATE TABLE IF NOT EXISTS users (
        user_cedula VARCHAR(32) NOT NULL UNIQUE,
        pin_hash VARCHAR(128) NOT NULL,
        full_name VARCHAR(200) NOT NULL,
        role VARCHAR(32) NOT NULL,
        is_active INTEGER NOT NULL,
        last_login_at TEXT,
        id TEXT NOT NULL PRIMARY KEY,
        company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_users_company_id ON users (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_users_user_cedula ON users (user_cedula)",
    "CREATE INDEX IF NOT EXISTS ix_users_role ON users (role)",
    r#"CREATE TABLE IF NOT EXISTS sync_batches (
        user_id TEXT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
        device_uuid VARCHAR(64) NOT NULL,
        received_count INTEGER NOT NULL,
        accepted_count INTEGER NOT NULL,
        rejected_count INTEGER NOT NULL,
        duplicate_count INTEGER NOT NULL,
        id TEXT NOT NULL PRIMARY KEY,
        company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_sync_batches_device_uuid ON sync_batches (device_uuid)",
    "CREATE INDEX IF NOT EXISTS ix_sync_batches_company_id ON sync_batches (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_sync_batches_user_id ON sync_batches (user_id)",
    r#"CREATE TABLE IF NOT EXISTS devices (
        device_uuid VARCHAR(64) NOT NULL,
        user_id TEXT REFERENCES users (id) ON DELETE SET NULL,
        platform VARCHAR(32),
        app_version VARCHAR(32),
        first_seen_at TEXT,
        last_seen_at TEXT,
        is_active INTEGER NOT NULL,
        id TEXT NOT NULL PRIMARY KEY,
        company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (company_id, device_uuid)
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_devices_company_id ON devices (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_devices_last_seen_at ON devices (last_seen_at)",
    "CREATE INDEX IF NOT EXISTS ix_devices_device_uuid ON devices (device_uuid)",
    "CREATE INDEX IF NOT EXISTS ix_devices_user_id ON devices (user_id)",
    r#"CREATE TABLE IF NOT EXISTS security_events (
        event_type VARCHAR(32) NOT NULL,
        user_id TEXT REFERENCES users (id) ON DELETE SET NULL,
        device_uuid VARCHAR(64),
        latitude REAL,
        longitude REAL,
        detail TEXT,
        id TEXT NOT NULL PRIMARY KEY,
        company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_security_events_company_id ON security_events (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_security_events_event_type ON security_events (event_type)",
    "CREATE INDEX IF NOT EXISTS ix_security_events_device_uuid ON security_events (device_uuid)",
    "CREATE INDEX IF NOT EXISTS ix_security_events_user_id ON security_events (user_id)",
    r#"CREATE TABLE IF NOT EXISTS trucks (
        license_plate VARCHAR(20) NOT NULL,
        model VARCHAR(100),
        assigned_driver_id TEXT REFERENCES users (id) ON DELETE SET NULL,
        is_active INTEGER NOT NULL,
        id TEXT NOT NULL PRIMARY KEY,
        company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (company_id, license_plate)
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_trucks_assigned_driver_id ON trucks (assigned_driver_id)",
    "CREATE INDEX IF NOT EXISTS ix_trucks_company_id ON trucks (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_trucks_license_plate ON trucks (license_plate)",
    r#"CREATE TABLE IF NOT EXISTS routes (
        truck_id TEXT NOT NULL REFERENCES trucks (id) ON DELETE CASCADE,
        route_date TEXT NOT NULL,
        status VARCHAR(32) NOT NULL,
        started_at TEXT,
        completed_at TEXT,
        notes VARCHAR(500),
        created_by_id TEXT REFERENCES users (id) ON DELETE SET NULL,
        id TEXT NOT NULL PRIMARY KEY,
        company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (truck_id, route_date)
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_routes_status ON routes (status)",
    "CREATE INDEX IF NOT EXISTS ix_routes_company_id ON routes (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_routes_truck_id ON routes (truck_id)",
    "CREATE INDEX IF NOT EXISTS ix_routes_route_date ON routes (route_date)",
    "CREATE INDEX IF NOT EXISTS ix_routes_created_by_id ON routes (created_by_id)",
    r#"CREATE TABLE IF NOT EXISTS route_details (
        route_id TEXT NOT NULL REFERENCES routes (id) ON DELETE CASCADE,
        product_id TEXT NOT NULL REFERENCES products (id) ON DELETE RESTRICT,
        assigned_quantity INTEGER NOT NULL,
        delivered_quantity INTEGER NOT NULL,
        status VARCHAR(32) NOT NULL,
        return_required INTEGER NOT NULL,
        rejection_reason VARCHAR(40),
        destination_label VARCHAR(200),
        destination_lat REAL,
        destination_lng REAL,
        id TEXT NOT NULL PRIMARY KEY,
        company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (route_id, product_id)
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_route_details_product_id ON route_details (product_id)",
    "CREATE INDEX IF NOT EXISTS ix_route_details_status ON route_details (status)",
    "CREATE INDEX IF NOT EXISTS ix_route_details_company_id ON route_details (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_route_details_route_id ON route_details (route_id)",
    r#"CREATE TABLE IF NOT EXISTS delivery_logs (
        route_detail_id TEXT NOT NULL REFERENCES route_details (id) ON DELETE CASCADE,
        driver_id TEXT NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
        scan_uuid VARCHAR(64) NOT NULL UNIQUE,
        action VARCHAR(32) NOT NULL,
        quantity INTEGER NOT NULL,
        scan_timestamp_utc TEXT NOT NULL,
        server_timestamp_utc TEXT NOT NULL,
        latitude REAL NOT NULL,
        longitude REAL NOT NULL,
        gps_accuracy_m REAL,
        device_uuid VARCHAR(64) NOT NULL,
        is_mocked_location INTEGER NOT NULL,
        synced_with_server INTEGER NOT NULL,
        via_offline_batch INTEGER NOT NULL,
        flags TEXT,
        pod_signature_url VARCHAR(500),
        pod_photo_url VARCHAR(500),
        rejection_reason VARCHAR(32),
        rejection_notes VARCHAR(500),
        sync_batch_id TEXT REFERENCES sync_batches (id) ON DELETE SET NULL,
        id TEXT NOT NULL PRIMARY KEY,
        company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_company_id ON delivery_logs (company_id)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_detail ON delivery_logs (route_detail_id, scan_timestamp_utc)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_driver_id ON delivery_logs (driver_id)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_driver_time ON delivery_logs (driver_id, scan_timestamp_utc)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_route_detail_id ON delivery_logs (route_detail_id)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_device_uuid ON delivery_logs (device_uuid)",
    "CREATE INDEX IF NOT EXISTS ix_delivery_logs_sync_batch_id ON delivery_logs (sync_batch_id)",
    r#"CREATE TABLE IF NOT EXISTS pod_files (
        kind VARCHAR(16) NOT NULL,
        content_type VARCHAR(64) NOT NULL,
        size_bytes INTEGER NOT NULL,
        sha256 VARCHAR(64) NOT NULL,
        data BLOB NOT NULL,
        id TEXT NOT NULL PRIMARY KEY,
        company_id TEXT NOT NULL REFERENCES companies (id) ON DELETE CASCADE,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_pod_files_company_id ON pod_files (company_id)",
    r#"CREATE TABLE IF NOT EXISTS revoked_tokens (
        jti VARCHAR(64) NOT NULL PRIMARY KEY,
        expires_at TEXT NOT NULL,
        revoked_at TEXT NOT NULL
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_revoked_tokens_expires_at ON revoked_tokens (expires_at)",
    r#"CREATE TABLE IF NOT EXISTS registration_requests (
        id TEXT NOT NULL PRIMARY KEY,
        company_name VARCHAR(200) NOT NULL,
        tax_id VARCHAR(50) NOT NULL,
        contact_name VARCHAR(200) NOT NULL,
        contact_email VARCHAR(200) NOT NULL,
        contact_phone VARCHAR(50) NOT NULL,
        admin_cedula VARCHAR(32) NOT NULL,
        admin_pin_hash VARCHAR(128) NOT NULL,
        max_trucks INTEGER NOT NULL,
        plan_type VARCHAR(32) NOT NULL,
        payment_method VARCHAR(32),
        payment_reference VARCHAR(120),
        payment_amount_usd REAL NOT NULL,
        notes TEXT,
        accepted_terms_at TEXT NOT NULL,
        accepted_ip VARCHAR(64),
        status VARCHAR(32) NOT NULL,
        review_notes TEXT,
        reviewed_at TEXT,
        created_company_id TEXT REFERENCES companies (id) ON DELETE SET NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )"#,
    "CREATE INDEX IF NOT EXISTS ix_registration_requests_status ON registration_requests (status)",
    "CREATE INDEX IF NOT EXISTS ix_registration_requests_tax_id ON registration_requests (tax_id)",
    "CREATE INDEX IF NOT EXISTS ix_registration_requests_admin_cedula ON registration_requests (admin_cedula)",
];

fn extract_ddl_object_name(stmt: &str) -> Option<&str> {
    let rest = stmt
        .strip_prefix("CREATE TABLE IF NOT EXISTS ")
        .or_else(|| stmt.strip_prefix("CREATE UNIQUE INDEX IF NOT EXISTS "))
        .or_else(|| stmt.strip_prefix("CREATE INDEX IF NOT EXISTS "))?;
    rest.split_whitespace().next()
}

pub async fn create_tables(db: &DbPool) -> Result<(), sqlx::Error> {
    if db.is_postgres() {
        for stmt in POSTGRES_DDL {
            if let Some(obj_name) = extract_ddl_object_name(stmt) {
                let row = db
                    .fetch_one(
                        "SELECT to_regclass($1) IS NOT NULL AS obj_exists",
                        &[crate::db::DbParam::Text(obj_name.to_string())],
                    )
                    .await?;
                if row.get_bool("obj_exists") {
                    continue;
                }
            }
            if let Err(err) = db.execute(stmt, &[]).await {
                let msg = err.to_string();
                if stmt.contains(" INDEX ") && msg.contains("must be owner of table") {
                    tracing::warn!(
                        "Skipping index creation (non-owner DB role): {msg}"
                    );
                    continue;
                }
                return Err(err);
            }
        }
        // Best-effort column widening & additive migrations on existing Postgres databases.
        for alter in [
            "ALTER TABLE routes ALTER COLUMN notes TYPE TEXT",
            "ALTER TABLE delivery_logs ALTER COLUMN rejection_notes TYPE TEXT",
            "ALTER TABLE products ADD COLUMN IF NOT EXISTS handling_tag VARCHAR(32)",
            "ALTER TABLE route_details ADD COLUMN IF NOT EXISTS destination_label VARCHAR(200)",
            "ALTER TABLE route_details ADD COLUMN IF NOT EXISTS destination_lat DOUBLE PRECISION",
            "ALTER TABLE route_details ADD COLUMN IF NOT EXISTS destination_lng DOUBLE PRECISION",
        ] {
            if let Err(err) = db.execute(alter, &[]).await {
                tracing::warn!("Skipping column migration ({alter}): {err}");
            }
        }
    } else {
        for stmt in SQLITE_DDL {
            db.execute(stmt, &[]).await?;
        }
        ensure_sqlite_columns(db).await?;
        migrate_legacy_sqlite_formats(db).await?;
    }
    tracing::info!("Tables ensured (12 tables).");
    Ok(())
}

async fn ensure_sqlite_columns(db: &DbPool) -> Result<(), sqlx::Error> {
    let additions: &[(&str, &str, &str)] = &[
        ("products", "handling_tag", "VARCHAR(32)"),
        ("route_details", "destination_label", "VARCHAR(200)"),
        ("route_details", "destination_lat", "REAL"),
        ("route_details", "destination_lng", "REAL"),
    ];
    for &(table, col, col_type) in additions {
        let rows = db
            .fetch_all(&format!("PRAGMA table_info({table})"), &[])
            .await?;
        let exists = rows.iter().any(|r| r.get_str("name") == col);
        if !exists {
            db.execute(
                &format!("ALTER TABLE {table} ADD COLUMN {col} {col_type}"),
                &[],
            )
            .await?;
        }
    }
    Ok(())
}

/// Normalize legacy SQLite rows created by Python/SQLAlchemy so existing local
/// `rutascan_demo.db` files upgrade seamlessly:
/// 1. 32-char unhyphenated hex UUIDs -> canonical 36-char hyphenated lowercase UUIDs.
/// 2. Space-separated UTC timestamps (`YYYY-MM-DD HH:MM:SS...`) -> RFC3339 (`T...Z`).
async fn migrate_legacy_sqlite_formats(db: &DbPool) -> Result<(), sqlx::Error> {
    const SQLITE_SCHEMA_VERSION: i64 = 1;

    let DbPool::Sqlite(pool) = db else {
        return Ok(());
    };

    let current_version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(pool)
        .await
        .unwrap_or(0);
    if current_version >= SQLITE_SCHEMA_VERSION {
        return Ok(());
    }

    let uuid_cols: &[(&str, &[&str])] = &[
        ("companies", &["id"]),
        ("products", &["id", "company_id"]),
        ("users", &["id", "company_id"]),
        ("sync_batches", &["id", "company_id", "user_id"]),
        ("devices", &["id", "company_id", "user_id"]),
        ("security_events", &["id", "company_id", "user_id"]),
        ("trucks", &["id", "company_id", "assigned_driver_id"]),
        ("routes", &["id", "company_id", "truck_id", "created_by_id"]),
        ("route_details", &["id", "company_id", "route_id", "product_id"]),
        (
            "delivery_logs",
            &["id", "company_id", "route_detail_id", "driver_id", "sync_batch_id"],
        ),
        ("pod_files", &["id", "company_id"]),
    ];

    let dt_cols: &[(&str, &[&str])] = &[
        ("companies", &["created_at", "updated_at"]),
        ("products", &["created_at", "updated_at"]),
        ("users", &["last_login_at", "created_at", "updated_at"]),
        ("sync_batches", &["created_at", "updated_at"]),
        ("devices", &["first_seen_at", "last_seen_at", "created_at", "updated_at"]),
        ("security_events", &["created_at", "updated_at"]),
        ("trucks", &["created_at", "updated_at"]),
        ("routes", &["started_at", "completed_at", "created_at", "updated_at"]),
        ("route_details", &["created_at", "updated_at"]),
        (
            "delivery_logs",
            &["scan_timestamp_utc", "server_timestamp_utc", "created_at", "updated_at"],
        ),
        ("pod_files", &["created_at", "updated_at"]),
        ("revoked_tokens", &["expires_at", "revoked_at"]),
    ];

    // Quick check: skip heavy PRAGMA toggle if no legacy rows exist.
    let mut has_legacy = false;
    for &(table, cols) in uuid_cols {
        for &col in cols {
            let row = db
                .fetch_one(
                    &format!(
                        "SELECT COUNT(*) AS cnt FROM {table} WHERE {col} IS NOT NULL AND LENGTH({col}) = 32 AND {col} NOT LIKE '%-%'"
                    ),
                    &[],
                )
                .await?;
            if row.get_i64("cnt") > 0 {
                has_legacy = true;
                break;
            }
        }
        if has_legacy {
            break;
        }
    }
    if !has_legacy {
        for &(table, cols) in dt_cols {
            for &col in cols {
                let row = db
                    .fetch_one(
                        &format!(
                            "SELECT COUNT(*) AS cnt FROM {table} WHERE {col} IS NOT NULL AND {col} LIKE '____-__-__ __:__:__%'"
                        ),
                        &[],
                    )
                    .await?;
                if row.get_i64("cnt") > 0 {
                    has_legacy = true;
                    break;
                }
            }
            if has_legacy {
                break;
            }
        }
    }

    if !has_legacy {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM companies")
            .fetch_one(pool)
            .await
            .unwrap_or(0);
        if count > 0 {
            let _ = sqlx::query(&format!("PRAGMA user_version = {SQLITE_SCHEMA_VERSION}"))
                .execute(pool)
                .await;
        }
        return Ok(());
    }

    tracing::info!("Migrating legacy Python/SQLAlchemy SQLite UUID and timestamp formats...");
    // SQLite requires PRAGMA foreign_keys = OFF outside a transaction to update PK/FKs together.
    let mut conn = pool.acquire().await?;
    sqlx::query("PRAGMA foreign_keys = OFF").execute(&mut *conn).await?;

    let migration_res: Result<(), sqlx::Error> = async {
        sqlx::query("BEGIN IMMEDIATE").execute(&mut *conn).await?;
        for &(table, cols) in uuid_cols {
            for &col in cols {
                let sql = format!(
                    "UPDATE {table}
                     SET {col} = LOWER(
                         SUBSTR({col}, 1, 8) || '-' ||
                         SUBSTR({col}, 9, 4) || '-' ||
                         SUBSTR({col}, 13, 4) || '-' ||
                         SUBSTR({col}, 17, 4) || '-' ||
                         SUBSTR({col}, 21, 12)
                     )
                     WHERE {col} IS NOT NULL AND LENGTH({col}) = 32 AND {col} NOT LIKE '%-%'"
                );
                sqlx::query(&sql).execute(&mut *conn).await?;
            }
        }
        for &(table, cols) in dt_cols {
            for &col in cols {
                let sql = format!(
                    "UPDATE {table}
                     SET {col} = CASE
                         WHEN {col} LIKE '%Z' OR {col} LIKE '%+__:__' THEN REPLACE({col}, ' ', 'T')
                         ELSE REPLACE({col}, ' ', 'T') || 'Z'
                     END
                     WHERE {col} IS NOT NULL AND {col} LIKE '____-__-__ __:__:__%'"
                );
                sqlx::query(&sql).execute(&mut *conn).await?;
            }
        }
        sqlx::query("COMMIT").execute(&mut *conn).await?;
        Ok(())
    }
    .await;

    if migration_res.is_err() {
        let _ = sqlx::query("ROLLBACK").execute(&mut *conn).await;
    } else {
        let _ = sqlx::query(&format!("PRAGMA user_version = {SQLITE_SCHEMA_VERSION}"))
            .execute(&mut *conn)
            .await;
    }
    let _ = sqlx::query("PRAGMA foreign_keys = ON").execute(&mut *conn).await;
    migration_res
}
