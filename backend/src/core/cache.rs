//! Redis cache with automatic in-memory fallback and rate-limit helpers.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use redis::AsyncCommands;
use redis::aio::ConnectionManager;
use tokio::sync::RwLock;
use url::Url;

#[derive(Debug, Clone)]
pub struct RateLimitResult {
    pub allowed: bool,
    pub remaining: i64,
    pub retry_after: i64,
}

#[derive(Debug, Clone)]
struct MemEntry {
    expires_at: Option<Instant>,
    value: String,
}

#[derive(Clone)]
pub struct Cache {
    redis: Arc<RwLock<Option<ConnectionManager>>>,
    memory: Arc<RwLock<HashMap<String, MemEntry>>>,
}

pub fn redact_url(raw: &str) -> String {
    match Url::parse(raw) {
        Ok(mut parsed) => {
            if parsed.host_str().is_none() {
                return "redis (URL no válida)".to_string();
            }
            let _ = parsed.set_username("");
            let _ = parsed.set_password(None);
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        }
        Err(_) => "redis (URL no válida)".to_string(),
    }
}

impl Default for Cache {
    fn default() -> Self {
        Self::new_memory()
    }
}

impl Cache {
    pub fn new_memory() -> Self {
        Self {
            redis: Arc::new(RwLock::new(None)),
            memory: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn connect(&self, url: &str) {
        let trimmed = url.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("disabled")
            || trimmed.eq_ignore_ascii_case("none")
            || trimmed.eq_ignore_ascii_case("memory")
        {
            tracing::info!("Cache: Redis disabled by configuration. Using in-memory cache.");
            *self.redis.write().await = None;
            return;
        }

        let client = match redis::Client::open(trimmed) {
            Ok(c) => c,
            Err(err) => {
                tracing::warn!(
                    "Cache: Redis unavailable ({err}) at {}. Using in-memory fallback.",
                    redact_url(trimmed)
                );
                *self.redis.write().await = None;
                return;
            }
        };

        let conn_fut = tokio::time::timeout(
            Duration::from_secs(2),
            ConnectionManager::new(client),
        )
        .await;

        match conn_fut {
            Ok(Ok(mut manager)) => {
                let ping: redis::RedisResult<String> =
                    redis::cmd("PING").query_async(&mut manager).await;
                if ping.is_ok() {
                    tracing::info!("Cache: connected to Redis at {}", redact_url(url));
                    *self.redis.write().await = Some(manager);
                } else {
                    tracing::warn!(
                        "Cache: Redis PING failed at {}. Using in-memory fallback.",
                        redact_url(url)
                    );
                    *self.redis.write().await = None;
                }
            }
            _ => {
                tracing::warn!(
                    "Cache: Redis unavailable at {}. Using in-memory fallback.",
                    redact_url(url)
                );
                *self.redis.write().await = None;
            }
        }
    }

    pub async fn backend(&self) -> &'static str {
        if self.redis.read().await.is_some() {
            "redis"
        } else {
            "memory"
        }
    }

    pub async fn clear_memory(&self) {
        *self.redis.write().await = None;
        self.memory.write().await.clear();
    }

    async fn get_redis(&self) -> Option<ConnectionManager> {
        self.redis.read().await.clone()
    }

    pub async fn get(&self, key: &str) -> Option<String> {
        if let Some(mut conn) = self.get_redis().await {
            match conn.get::<_, Option<String>>(key).await {
                Ok(v) => return v,
                Err(err) => {
                    tracing::warn!("Cache: Redis GET error ({err}); falling back to memory for this call.");
                }
            }
        }
        let mut mem = self.memory.write().await;
        if let Some(entry) = mem.get(key) {
            if let Some(exp) = entry.expires_at
                && exp < Instant::now()
            {
                mem.remove(key);
                return None;
            }
            return Some(entry.value.clone());
        }
        None
    }

    pub async fn set(&self, key: &str, value: &str, ttl_seconds: Option<u64>) {
        if let Some(mut conn) = self.get_redis().await {
            let res: redis::RedisResult<()> = if let Some(ttl) = ttl_seconds {
                conn.set_ex(key, value, ttl).await
            } else {
                conn.set(key, value).await
            };
            if res.is_ok() {
                return;
            }
            if let Err(err) = res {
                tracing::warn!("Cache: Redis SET error ({err}); falling back to memory for this call.");
            }
        }
        let expires_at = ttl_seconds.map(|s| Instant::now() + Duration::from_secs(s));
        self.memory.write().await.insert(
            key.to_string(),
            MemEntry {
                expires_at,
                value: value.to_string(),
            },
        );
    }

    pub async fn delete(&self, key: &str) {
        if let Some(mut conn) = self.get_redis().await {
            if conn.del::<_, i64>(key).await.is_ok() {
                return;
            }
            tracing::warn!("Cache: Redis DEL error; falling back to memory for this call.");
        }
        self.memory.write().await.remove(key);
    }

    pub async fn incr(&self, key: &str, ttl_seconds: u64) -> i64 {
        if let Some(mut conn) = self.get_redis().await {
            let res: redis::RedisResult<(i64, i64)> = redis::pipe()
                .incr(key, 1)
                .ttl(key)
                .query_async(&mut conn)
                .await;
            match res {
                Ok((count, ttl)) => {
                    if ttl < 0 {
                        let _: redis::RedisResult<bool> =
                            conn.expire(key, ttl_seconds as i64).await;
                    }
                    return count;
                }
                Err(err) => {
                    tracing::warn!("Cache: Redis INCR error ({err}); falling back to memory for this call.");
                }
            }
        }
        let mut mem = self.memory.write().await;
        let now = Instant::now();
        let (expires_at, current) = match mem.get(key) {
            Some(entry) if entry.expires_at.map(|e| e >= now).unwrap_or(false) => {
                (entry.expires_at, entry.value.parse::<i64>().unwrap_or(0))
            }
            _ => (Some(now + Duration::from_secs(ttl_seconds)), 0),
        };
        let next = current + 1;
        mem.insert(
            key.to_string(),
            MemEntry {
                expires_at,
                value: next.to_string(),
            },
        );
        next
    }

    pub async fn ttl(&self, key: &str) -> i64 {
        if let Some(mut conn) = self.get_redis().await {
            match conn.ttl::<_, i64>(key).await {
                Ok(t) => return t.max(0),
                Err(err) => {
                    tracing::warn!("Cache: Redis TTL error ({err}); falling back to memory for this call.");
                }
            }
        }
        let mem = self.memory.read().await;
        if let Some(entry) = mem.get(key)
            && let Some(exp) = entry.expires_at
        {
            let now = Instant::now();
            if exp > now {
                return (exp - now).as_secs() as i64;
            }
        }
        0
    }

    pub async fn rate_limit(&self, key: &str, limit: i64, window_seconds: i64) -> RateLimitResult {
        let current = match self.get(key).await.and_then(|s| s.parse::<i64>().ok()) {
            Some(v) => v,
            None => {
                return RateLimitResult {
                    allowed: true,
                    remaining: limit,
                    retry_after: 0,
                };
            }
        };
        if current >= limit {
            let t = self.ttl(key).await;
            return RateLimitResult {
                allowed: false,
                remaining: 0,
                retry_after: if t > 0 { t } else { window_seconds },
            };
        }
        RateLimitResult {
            allowed: true,
            remaining: limit - current,
            retry_after: 0,
        }
    }

    pub async fn check_rate_limit(
        &self,
        scope: &str,
        identifier: &str,
        max_attempts: i64,
        window_seconds: i64,
    ) -> RateLimitResult {
        self.rate_limit(&format!("rl:{scope}:{identifier}"), max_attempts, window_seconds)
            .await
    }

    pub async fn register_failed_attempt(
        &self,
        scope: &str,
        identifier: &str,
        window_seconds: u64,
    ) -> i64 {
        self.incr(&format!("rl:{scope}:{identifier}"), window_seconds)
            .await
    }

    pub async fn reset_rate_limit(&self, scope: &str, identifier: &str) {
        self.delete(&format!("rl:{scope}:{identifier}")).await;
    }
}
