//! Security headers (CSP, HSTS, X-Frame-Options, nosniff) + Cache-Control rules.

use axum::{
    extract::{Request, State},
    http::{HeaderName, HeaderValue, Method, header},
    middleware::Next,
    response::Response,
};

use crate::AppState;

const CSP_VALUE: &str = "default-src 'self'; \
    script-src 'self' 'unsafe-inline'; \
    style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: https://tile.openstreetmap.org https://*.tile.openstreetmap.org; \
    connect-src 'self' https://tile.openstreetmap.org https://*.tile.openstreetmap.org; \
    font-src 'self' data:; \
    frame-src https://www.openstreetmap.org; \
    frame-ancestors 'none'; \
    base-uri 'self'; \
    form-action 'self'";

fn insert_if_missing(headers: &mut axum::http::HeaderMap, name: HeaderName, value: &'static str) {
    if !headers.contains_key(&name) {
        headers.insert(name, HeaderValue::from_static(value));
    }
}

pub async fn security_headers_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_string();

    let mut response = next.run(req).await;
    let headers = response.headers_mut();

    insert_if_missing(headers, header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    insert_if_missing(headers, header::X_FRAME_OPTIONS, "DENY");
    insert_if_missing(
        headers,
        header::REFERRER_POLICY,
        "strict-origin-when-cross-origin",
    );
    insert_if_missing(
        headers,
        HeaderName::from_static("permissions-policy"),
        "geolocation=(self), camera=(), microphone=()",
    );
    insert_if_missing(headers, header::CONTENT_SECURITY_POLICY, CSP_VALUE);

    if state.settings.is_production() {
        insert_if_missing(
            headers,
            header::STRICT_TRANSPORT_SECURITY,
            "max-age=15552000; includeSubDomains",
        );
    }

    if method == Method::GET || method == Method::HEAD {
        if path.starts_with("/app/assets/") || path.starts_with("/_next/static/") {
            insert_if_missing(
                headers,
                header::CACHE_CONTROL,
                "public, max-age=31536000, immutable",
            );
        } else if matches!(
            path.as_str(),
            "/" | "/index.html" | "/app" | "/app/" | "/app/index.html"
        ) {
            insert_if_missing(headers, header::CACHE_CONTROL, "no-cache");
        }
    }

    response
}
