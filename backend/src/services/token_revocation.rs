//! Durable JWT revocation: database is authoritative, cache is a fast path.

use chrono::{DateTime, Utc};

use crate::core::cache::Cache;
use crate::core::geo::utcnow;
use crate::db::{DbParam, DbPool};

fn cache_key(jti: &str) -> String {
    format!("revoked:{jti}")
}

fn seconds_left(expires_at: DateTime<Utc>) -> i64 {
    (expires_at - utcnow()).num_seconds().max(0)
}

async fn remember(cache: &Cache, jti: &str, expires_at: DateTime<Utc>) {
    let ttl = seconds_left(expires_at);
    if ttl > 0 {
        cache.set(&cache_key(jti), "1", Some(ttl as u64)).await;
    }
}

pub async fn revoke_token(
    db: &DbPool,
    cache: &Cache,
    jti: Option<&str>,
    expires_at: Option<DateTime<Utc>>,
) -> Result<(), sqlx::Error> {
    let (Some(jti), Some(exp)) = (jti, expires_at) else {
        return Ok(());
    };
    if jti.is_empty() || seconds_left(exp) <= 0 {
        return Ok(());
    }

    let now = utcnow();
    db.execute(
        "INSERT INTO revoked_tokens (jti, expires_at, revoked_at)
         VALUES ($1, $2, $3)
         ON CONFLICT (jti) DO NOTHING",
        &[
            DbParam::Text(jti.to_string()),
            DbParam::DateTime(exp),
            DbParam::DateTime(now),
        ],
    )
    .await?;

    // Opportunistic cleanup of already-expired revocations.
    db.execute(
        "DELETE FROM revoked_tokens WHERE expires_at < $1",
        &[DbParam::DateTime(now)],
    )
    .await?;

    remember(cache, jti, exp).await;
    Ok(())
}

pub async fn is_token_revoked(
    db: &DbPool,
    cache: &Cache,
    jti: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let Some(jti) = jti.filter(|s| !s.is_empty()) else {
        return Ok(false);
    };

    if cache.get(&cache_key(jti)).await.is_some() {
        return Ok(true);
    }

    let row = db
        .fetch_optional(
            "SELECT expires_at FROM revoked_tokens WHERE jti = $1",
            &[DbParam::Text(jti.to_string())],
        )
        .await?;

    let Some(row) = row else {
        return Ok(false);
    };
    let expires_at = row.get_datetime("expires_at");
    if seconds_left(expires_at) <= 0 {
        return Ok(false);
    }
    remember(cache, jti, expires_at).await;
    Ok(true)
}
