//! Dual-backend SQLx database abstraction supporting PostgreSQL (Supabase/Render)
//! and SQLite (local desktop / in-memory tests) with identical SQL & types.

pub mod init_db;
pub mod schema;

use std::str::FromStr;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use rust_decimal::Decimal;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};
use serde_json::Value;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions, PgRow};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteRow};
use sqlx::{PgPool, Postgres, Row, Sqlite, SqlitePool, Transaction};
use uuid::Uuid;

#[derive(Clone, Debug)]
pub enum DbPool {
    Postgres(PgPool),
    Sqlite(SqlitePool),
}

pub enum DbTx<'a> {
    Postgres(Transaction<'a, Postgres>),
    Sqlite(Transaction<'a, Sqlite>),
}

#[derive(Debug, Clone)]
pub enum DbParam {
    Text(String),
    OptText(Option<String>),
    Uuid(Uuid),
    OptUuid(Option<Uuid>),
    I32(i32),
    I64(i64),
    F64(f64),
    OptF64(Option<f64>),
    Decimal(f64),
    Bool(bool),
    Date(NaiveDate),
    DateTime(DateTime<Utc>),
    OptDateTime(Option<DateTime<Utc>>),
    Json(Option<Value>),
    Bytes(Vec<u8>),
}

pub enum DbRow {
    Postgres(PgRow),
    Sqlite(SqliteRow),
}

/// Normalize SQLAlchemy-style URLs (`postgresql+psycopg2://`, `sqlite+pysqlite:///`)
/// into native SQLx connection strings.
pub fn normalize_database_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("postgresql+psycopg2://") {
        return format!("postgresql://{rest}");
    }
    if let Some(rest) = trimmed.strip_prefix("postgresql+psycopg://") {
        return format!("postgresql://{rest}");
    }
    if let Some(rest) = trimmed.strip_prefix("postgres+psycopg2://") {
        return format!("postgres://{rest}");
    }
    if let Some(rest) = trimmed.strip_prefix("sqlite+pysqlite://") {
        if rest == "/:memory:" || rest == ":memory:" {
            return "sqlite::memory:".to_string();
        }
        return format!("sqlite://{rest}");
    }
    if trimmed == "sqlite:///:memory:" {
        return "sqlite::memory:".to_string();
    }
    trimmed.to_string()
}

pub fn is_sqlite_url(url: &str) -> bool {
    let norm = normalize_database_url(url);
    norm.starts_with("sqlite:")
}

/// Convert PostgreSQL `$1, $2, ...` placeholders into SQLite `?1, ?2, ...`,
/// skipping single-quoted SQL string literals.
pub fn translate_placeholders_for_sqlite(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let chars: Vec<char> = sql.chars().collect();
    let mut i = 0;
    let mut in_single_quote = false;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\'' {
            out.push(ch);
            if in_single_quote && i + 1 < chars.len() && chars[i + 1] == '\'' {
                out.push('\'');
                i += 2;
                continue;
            }
            in_single_quote = !in_single_quote;
            i += 1;
            continue;
        }
        if !in_single_quote && ch == '$' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
            out.push('?');
            i += 1;
            while i < chars.len() && chars[i].is_ascii_digit() {
                out.push(chars[i]);
                i += 1;
            }
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

pub fn is_unique_violation(err: &sqlx::Error) -> bool {
    if let sqlx::Error::Database(db_err) = err {
        if let Some(code) = db_err.code() {
            // Postgres 23505, SQLite 2067 (SQLITE_CONSTRAINT_UNIQUE) / 1555 (PRIMARYKEY)
            if code == "23505" || code == "2067" || code == "1555" {
                return true;
            }
        }
        let msg = db_err.message();
        if msg.contains("UNIQUE constraint failed") || msg.contains("duplicate key value") {
            return true;
        }
    }
    false
}

fn bind_pg<'q>(
    mut q: sqlx::query::Query<'q, Postgres, sqlx::postgres::PgArguments>,
    params: &'q [DbParam],
) -> sqlx::query::Query<'q, Postgres, sqlx::postgres::PgArguments> {
    for p in params {
        q = match p {
            DbParam::Text(v) => q.bind(v.as_str()),
            DbParam::OptText(v) => q.bind(v.as_deref()),
            DbParam::Uuid(v) => q.bind(*v),
            DbParam::OptUuid(v) => q.bind(*v),
            DbParam::I32(v) => q.bind(*v),
            DbParam::I64(v) => q.bind(*v),
            DbParam::F64(v) => q.bind(*v),
            DbParam::OptF64(v) => q.bind(*v),
            DbParam::Decimal(v) => {
                let dec = Decimal::from_f64(*v).unwrap_or_default().round_dp(3);
                q.bind(dec)
            }
            DbParam::Bool(v) => q.bind(*v),
            DbParam::Date(v) => q.bind(*v),
            DbParam::DateTime(v) => q.bind(*v),
            DbParam::OptDateTime(v) => q.bind(*v),
            DbParam::Json(v) => q.bind(v.as_ref().map(sqlx::types::Json)),
            DbParam::Bytes(v) => q.bind(v.as_slice()),
        };
    }
    q
}

fn bind_sqlite<'q>(
    mut q: sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments<'q>>,
    params: &'q [DbParam],
) -> sqlx::query::Query<'q, Sqlite, sqlx::sqlite::SqliteArguments<'q>> {
    for p in params {
        q = match p {
            DbParam::Text(v) => q.bind(v.as_str()),
            DbParam::OptText(v) => q.bind(v.as_deref()),
            DbParam::Uuid(v) => q.bind(v.to_string()),
            DbParam::OptUuid(v) => q.bind(v.map(|u| u.to_string())),
            DbParam::I32(v) => q.bind(*v),
            DbParam::I64(v) => q.bind(*v),
            DbParam::F64(v) => q.bind(*v),
            DbParam::OptF64(v) => q.bind(*v),
            DbParam::Decimal(v) => q.bind(*v),
            DbParam::Bool(v) => q.bind(*v),
            DbParam::Date(v) => q.bind(v.format("%Y-%m-%d").to_string()),
            DbParam::DateTime(v) => {
                q.bind(v.to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
            }
            DbParam::OptDateTime(v) => {
                q.bind(v.map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Micros, true)))
            }
            DbParam::Json(v) => q.bind(v.as_ref().map(|j| j.to_string())),
            DbParam::Bytes(v) => q.bind(v.as_slice()),
        };
    }
    q
}

fn sqlite_connect_options(url: &str) -> Result<(SqliteConnectOptions, bool), sqlx::Error> {
    let is_memory = url == "sqlite::memory:" || url.contains(":memory:");
    let mut opts = if is_memory {
        SqliteConnectOptions::from_str("sqlite::memory:")?
    } else {
        let clean_no_query = url.split('?').next().unwrap_or(url);
        let path_part = if let Some(after_three) = clean_no_query.strip_prefix("sqlite:///") {
            let is_win_drive = after_three.len() >= 2
                && after_three.as_bytes()[0].is_ascii_alphabetic()
                && after_three.as_bytes()[1] == b':';
            if after_three.starts_with("./")
                || after_three.starts_with("../")
                || after_three.starts_with('/')
                || is_win_drive
            {
                after_three.to_string()
            } else {
                // Standard RFC/SQLite 3-slash absolute path: sqlite:///var/data/app.db -> /var/data/app.db
                format!("/{after_three}")
            }
        } else if let Some(after_two) = clean_no_query.strip_prefix("sqlite://") {
            after_two.to_string()
        } else if let Some(after_one) = clean_no_query.strip_prefix("sqlite:") {
            after_one.to_string()
        } else {
            clean_no_query.to_string()
        };
        SqliteConnectOptions::new()
            .filename(path_part)
            .create_if_missing(true)
    };
    opts = opts.foreign_keys(true).busy_timeout(Duration::from_secs(10));
    if !is_memory {
        opts = opts.journal_mode(SqliteJournalMode::Wal);
    }
    Ok((opts, is_memory))
}

impl DbPool {
    pub async fn connect(raw_url: &str) -> Result<Self, sqlx::Error> {
        let url = normalize_database_url(raw_url);
        if url.starts_with("sqlite:") {
            let (opts, is_memory) = sqlite_connect_options(&url)?;
            let max_conns = if is_memory { 1 } else { 8 };
            let pool = SqlitePoolOptions::new()
                .max_connections(max_conns)
                .acquire_timeout(Duration::from_secs(5))
                .connect_with(opts)
                .await?;
            Ok(Self::Sqlite(pool))
        } else {
            // statement_cache_capacity(0) keeps Supabase / PgBouncer transaction pooler happy.
            let opts = PgConnectOptions::from_str(&url)?.statement_cache_capacity(0);
            let pool = PgPoolOptions::new()
                .max_connections(10)
                .acquire_timeout(Duration::from_secs(5))
                .connect_with(opts)
                .await?;
            Ok(Self::Postgres(pool))
        }
    }

    pub fn connect_lazy(raw_url: &str) -> Result<Self, sqlx::Error> {
        let url = normalize_database_url(raw_url);
        if url.starts_with("sqlite:") {
            let (opts, is_memory) = sqlite_connect_options(&url)?;
            let max_conns = if is_memory { 1 } else { 8 };
            let pool = SqlitePoolOptions::new()
                .max_connections(max_conns)
                .acquire_timeout(Duration::from_secs(3))
                .connect_lazy_with(opts);
            Ok(Self::Sqlite(pool))
        } else {
            let opts = PgConnectOptions::from_str(&url)?.statement_cache_capacity(0);
            let pool = PgPoolOptions::new()
                .max_connections(10)
                .acquire_timeout(Duration::from_secs(3))
                .connect_lazy_with(opts);
            Ok(Self::Postgres(pool))
        }
    }

    pub fn is_postgres(&self) -> bool {
        matches!(self, Self::Postgres(_))
    }

    pub async fn ping(&self) -> bool {
        self.execute("SELECT 1", &[]).await.is_ok()
    }

    pub async fn begin(&self) -> Result<DbTx<'_>, sqlx::Error> {
        match self {
            Self::Postgres(pool) => Ok(DbTx::Postgres(pool.begin().await?)),
            Self::Sqlite(pool) => Ok(DbTx::Sqlite(pool.begin().await?)),
        }
    }

    pub async fn execute(&self, sql: &str, params: &[DbParam]) -> Result<u64, sqlx::Error> {
        match self {
            Self::Postgres(pool) => {
                let res = bind_pg(sqlx::query(sql), params).execute(pool).await?;
                Ok(res.rows_affected())
            }
            Self::Sqlite(pool) => {
                let translated = translate_placeholders_for_sqlite(sql);
                let res = bind_sqlite(sqlx::query(&translated), params)
                    .execute(pool)
                    .await?;
                Ok(res.rows_affected())
            }
        }
    }

    pub async fn fetch_all(&self, sql: &str, params: &[DbParam]) -> Result<Vec<DbRow>, sqlx::Error> {
        match self {
            Self::Postgres(pool) => {
                let rows = bind_pg(sqlx::query(sql), params).fetch_all(pool).await?;
                Ok(rows.into_iter().map(DbRow::Postgres).collect())
            }
            Self::Sqlite(pool) => {
                let translated = translate_placeholders_for_sqlite(sql);
                let rows = bind_sqlite(sqlx::query(&translated), params)
                    .fetch_all(pool)
                    .await?;
                Ok(rows.into_iter().map(DbRow::Sqlite).collect())
            }
        }
    }

    pub async fn fetch_optional(
        &self,
        sql: &str,
        params: &[DbParam],
    ) -> Result<Option<DbRow>, sqlx::Error> {
        match self {
            Self::Postgres(pool) => {
                let row = bind_pg(sqlx::query(sql), params).fetch_optional(pool).await?;
                Ok(row.map(DbRow::Postgres))
            }
            Self::Sqlite(pool) => {
                let translated = translate_placeholders_for_sqlite(sql);
                let row = bind_sqlite(sqlx::query(&translated), params)
                    .fetch_optional(pool)
                    .await?;
                Ok(row.map(DbRow::Sqlite))
            }
        }
    }

    pub async fn fetch_one(&self, sql: &str, params: &[DbParam]) -> Result<DbRow, sqlx::Error> {
        match self {
            Self::Postgres(pool) => {
                let row = bind_pg(sqlx::query(sql), params).fetch_one(pool).await?;
                Ok(DbRow::Postgres(row))
            }
            Self::Sqlite(pool) => {
                let translated = translate_placeholders_for_sqlite(sql);
                let row = bind_sqlite(sqlx::query(&translated), params)
                    .fetch_one(pool)
                    .await?;
                Ok(DbRow::Sqlite(row))
            }
        }
    }
}

impl<'a> DbTx<'a> {
    pub fn is_postgres(&self) -> bool {
        matches!(self, Self::Postgres(_))
    }

    pub async fn commit(self) -> Result<(), sqlx::Error> {
        match self {
            Self::Postgres(tx) => tx.commit().await,
            Self::Sqlite(tx) => tx.commit().await,
        }
    }

    pub async fn rollback(self) -> Result<(), sqlx::Error> {
        match self {
            Self::Postgres(tx) => tx.rollback().await,
            Self::Sqlite(tx) => tx.rollback().await,
        }
    }

    pub async fn savepoint(&mut self, name: &str) -> Result<(), sqlx::Error> {
        self.execute(&format!("SAVEPOINT {name}"), &[]).await?;
        Ok(())
    }

    pub async fn release_savepoint(&mut self, name: &str) -> Result<(), sqlx::Error> {
        self.execute(&format!("RELEASE SAVEPOINT {name}"), &[]).await?;
        Ok(())
    }

    pub async fn rollback_to_savepoint(&mut self, name: &str) -> Result<(), sqlx::Error> {
        self.execute(&format!("ROLLBACK TO SAVEPOINT {name}"), &[])
            .await?;
        self.execute(&format!("RELEASE SAVEPOINT {name}"), &[]).await?;
        Ok(())
    }

    pub async fn execute(&mut self, sql: &str, params: &[DbParam]) -> Result<u64, sqlx::Error> {
        match self {
            Self::Postgres(tx) => {
                let res = bind_pg(sqlx::query(sql), params).execute(&mut **tx).await?;
                Ok(res.rows_affected())
            }
            Self::Sqlite(tx) => {
                let translated = translate_placeholders_for_sqlite(sql);
                let res = bind_sqlite(sqlx::query(&translated), params)
                    .execute(&mut **tx)
                    .await?;
                Ok(res.rows_affected())
            }
        }
    }

    pub async fn fetch_all(
        &mut self,
        sql: &str,
        params: &[DbParam],
    ) -> Result<Vec<DbRow>, sqlx::Error> {
        match self {
            Self::Postgres(tx) => {
                let rows = bind_pg(sqlx::query(sql), params).fetch_all(&mut **tx).await?;
                Ok(rows.into_iter().map(DbRow::Postgres).collect())
            }
            Self::Sqlite(tx) => {
                let translated = translate_placeholders_for_sqlite(sql);
                let rows = bind_sqlite(sqlx::query(&translated), params)
                    .fetch_all(&mut **tx)
                    .await?;
                Ok(rows.into_iter().map(DbRow::Sqlite).collect())
            }
        }
    }

    pub async fn fetch_optional(
        &mut self,
        sql: &str,
        params: &[DbParam],
    ) -> Result<Option<DbRow>, sqlx::Error> {
        match self {
            Self::Postgres(tx) => {
                let row = bind_pg(sqlx::query(sql), params)
                    .fetch_optional(&mut **tx)
                    .await?;
                Ok(row.map(DbRow::Postgres))
            }
            Self::Sqlite(tx) => {
                let translated = translate_placeholders_for_sqlite(sql);
                let row = bind_sqlite(sqlx::query(&translated), params)
                    .fetch_optional(&mut **tx)
                    .await?;
                Ok(row.map(DbRow::Sqlite))
            }
        }
    }

    pub async fn fetch_one(&mut self, sql: &str, params: &[DbParam]) -> Result<DbRow, sqlx::Error> {
        match self {
            Self::Postgres(tx) => {
                let row = bind_pg(sqlx::query(sql), params).fetch_one(&mut **tx).await?;
                Ok(DbRow::Postgres(row))
            }
            Self::Sqlite(tx) => {
                let translated = translate_placeholders_for_sqlite(sql);
                let row = bind_sqlite(sqlx::query(&translated), params)
                    .fetch_one(&mut **tx)
                    .await?;
                Ok(DbRow::Sqlite(row))
            }
        }
    }
}

fn parse_uuid_str(s: &str) -> Uuid {
    Uuid::parse_str(s).unwrap_or_else(|_| Uuid::nil())
}

fn parse_datetime_str(s: &str) -> DateTime<Utc> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return dt.with_timezone(&Utc);
    }
    for fmt in [
        "%Y-%m-%d %H:%M:%S%.f%:z",
        "%Y-%m-%d %H:%M:%S%:z",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(dt) = DateTime::parse_from_str(s, fmt) {
            return dt.with_timezone(&Utc);
        }
        if let Ok(naive) = NaiveDateTime::parse_from_str(s, fmt) {
            return naive.and_utc();
        }
    }
    Utc::now()
}

fn parse_date_str(s: &str) -> NaiveDate {
    let prefix: String = s.chars().take(10).collect();
    NaiveDate::parse_from_str(&prefix, "%Y-%m-%d")
        .unwrap_or_else(|_| NaiveDate::from_ymd_opt(1970, 1, 1).unwrap())
}

impl DbRow {
    pub fn get_str(&self, col: &str) -> String {
        match self {
            Self::Postgres(r) => r.try_get::<String, _>(col).unwrap_or_default(),
            Self::Sqlite(r) => r.try_get::<String, _>(col).unwrap_or_default(),
        }
    }

    pub fn get_opt_str(&self, col: &str) -> Option<String> {
        match self {
            Self::Postgres(r) => r.try_get::<Option<String>, _>(col).ok().flatten(),
            Self::Sqlite(r) => r.try_get::<Option<String>, _>(col).ok().flatten(),
        }
    }

    pub fn get_uuid(&self, col: &str) -> Uuid {
        match self {
            Self::Postgres(r) => r.try_get::<Uuid, _>(col).unwrap_or_else(|_| Uuid::nil()),
            Self::Sqlite(r) => r
                .try_get::<String, _>(col)
                .map(|s| parse_uuid_str(&s))
                .unwrap_or_else(|_| Uuid::nil()),
        }
    }

    pub fn get_opt_uuid(&self, col: &str) -> Option<Uuid> {
        match self {
            Self::Postgres(r) => r.try_get::<Option<Uuid>, _>(col).ok().flatten(),
            Self::Sqlite(r) => r
                .try_get::<Option<String>, _>(col)
                .ok()
                .flatten()
                .and_then(|s| Uuid::parse_str(&s).ok()),
        }
    }

    pub fn get_i32(&self, col: &str) -> i32 {
        match self {
            Self::Postgres(r) => r
                .try_get::<i32, _>(col)
                .or_else(|_| r.try_get::<i64, _>(col).map(|v| v as i32))
                .unwrap_or(0),
            Self::Sqlite(r) => r
                .try_get::<i32, _>(col)
                .or_else(|_| r.try_get::<i64, _>(col).map(|v| v as i32))
                .unwrap_or(0),
        }
    }

    pub fn get_i64(&self, col: &str) -> i64 {
        match self {
            Self::Postgres(r) => r
                .try_get::<i64, _>(col)
                .or_else(|_| r.try_get::<i32, _>(col).map(|v| v as i64))
                .or_else(|_| {
                    r.try_get::<Decimal, _>(col)
                        .map(|d| d.to_i64().unwrap_or(0))
                })
                .unwrap_or(0),
            Self::Sqlite(r) => r
                .try_get::<i64, _>(col)
                .or_else(|_| r.try_get::<i32, _>(col).map(|v| v as i64))
                .unwrap_or(0),
        }
    }

    pub fn get_f64(&self, col: &str) -> f64 {
        match self {
            Self::Postgres(r) => r
                .try_get::<f64, _>(col)
                .or_else(|_| {
                    r.try_get::<Decimal, _>(col)
                        .map(|d| d.to_f64().unwrap_or(0.0))
                })
                .unwrap_or(0.0),
            Self::Sqlite(r) => r.try_get::<f64, _>(col).unwrap_or(0.0),
        }
    }

    pub fn get_opt_f64(&self, col: &str) -> Option<f64> {
        match self {
            Self::Postgres(r) => r.try_get::<Option<f64>, _>(col).ok().flatten(),
            Self::Sqlite(r) => r.try_get::<Option<f64>, _>(col).ok().flatten(),
        }
    }

    pub fn get_bool(&self, col: &str) -> bool {
        match self {
            Self::Postgres(r) => r.try_get::<bool, _>(col).unwrap_or(false),
            Self::Sqlite(r) => r
                .try_get::<bool, _>(col)
                .or_else(|_| r.try_get::<i32, _>(col).map(|v| v != 0))
                .unwrap_or(false),
        }
    }

    pub fn get_date(&self, col: &str) -> NaiveDate {
        match self {
            Self::Postgres(r) => r
                .try_get::<NaiveDate, _>(col)
                .unwrap_or_else(|_| NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()),
            Self::Sqlite(r) => r
                .try_get::<String, _>(col)
                .map(|s| parse_date_str(&s))
                .unwrap_or_else(|_| NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()),
        }
    }

    pub fn get_opt_date(&self, col: &str) -> Option<NaiveDate> {
        match self {
            Self::Postgres(r) => r.try_get::<Option<NaiveDate>, _>(col).ok().flatten(),
            Self::Sqlite(r) => r
                .try_get::<Option<String>, _>(col)
                .ok()
                .flatten()
                .map(|s| parse_date_str(&s)),
        }
    }

    pub fn get_datetime(&self, col: &str) -> DateTime<Utc> {
        match self {
            Self::Postgres(r) => r
                .try_get::<DateTime<Utc>, _>(col)
                .unwrap_or_else(|_| Utc::now()),
            Self::Sqlite(r) => r
                .try_get::<String, _>(col)
                .map(|s| parse_datetime_str(&s))
                .unwrap_or_else(|_| Utc::now()),
        }
    }

    pub fn get_opt_datetime(&self, col: &str) -> Option<DateTime<Utc>> {
        match self {
            Self::Postgres(r) => r.try_get::<Option<DateTime<Utc>>, _>(col).ok().flatten(),
            Self::Sqlite(r) => r
                .try_get::<Option<String>, _>(col)
                .ok()
                .flatten()
                .map(|s| parse_datetime_str(&s)),
        }
    }

    pub fn get_json(&self, col: &str) -> Option<Value> {
        match self {
            Self::Postgres(r) => r
                .try_get::<Option<sqlx::types::Json<Value>>, _>(col)
                .ok()
                .flatten()
                .map(|j| j.0),
            Self::Sqlite(r) => r
                .try_get::<Option<String>, _>(col)
                .ok()
                .flatten()
                .and_then(|s| serde_json::from_str(&s).ok()),
        }
    }

    pub fn get_bytes(&self, col: &str) -> Vec<u8> {
        match self {
            Self::Postgres(r) => r.try_get::<Vec<u8>, _>(col).unwrap_or_default(),
            Self::Sqlite(r) => r.try_get::<Vec<u8>, _>(col).unwrap_or_default(),
        }
    }
}

/// Build an `IN ($start, $start+1, ...)` placeholder clause.
pub fn in_placeholders(start_index: usize, count: usize) -> String {
    (start_index..start_index + count)
        .map(|i| format!("${i}"))
        .collect::<Vec<_>>()
        .join(", ")
}
