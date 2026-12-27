use axum::{
    extract::{
        FromRequest, FromRequestParts, Path, Query, Request,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
    Json,
};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

#[derive(Debug, Clone)]
pub struct AppError {
    pub status: StatusCode,
    pub message: String,
    pub code: Option<String>,
    pub extra: Map<String, Value>,
}

impl AppError {
    pub fn new(status: StatusCode, message: impl Into<String>, code: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            code: Some(code.into()),
            extra: Map::new(),
        }
    }

    pub fn with_extra(mut self, key: impl Into<String>, value: Value) -> Self {
        self.extra.insert(key.into(), value);
        self
    }

    pub fn with_map(mut self, extra: Map<String, Value>) -> Self {
        for (k, v) in extra {
            self.extra.insert(k, v);
        }
        self
    }

    pub fn bad_request(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message, code)
    }

    pub fn unauthorized(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, message, code)
    }

    pub fn payment_required(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::new(StatusCode::PAYMENT_REQUIRED, message, code)
    }

    pub fn forbidden(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, message, code)
    }

    pub fn not_found(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message, code)
    }

    pub fn conflict(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, message, code)
    }

    pub fn payload_too_large(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::new(StatusCode::PAYLOAD_TOO_LARGE, message, code)
    }

    pub fn unsupported_media_type(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, message, code)
    }

    pub fn unprocessable(message: impl Into<String>, code: impl Into<String>) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, message, code)
    }

    pub fn validation(field: &str, msg: &str) -> Self {
        let message = if field.is_empty() {
            format!("Datos inválidos: {msg}")
        } else {
            format!("Datos inválidos ({field}): {msg}")
        };
        let mut extra = Map::new();
        extra.insert(
            "errors".to_string(),
            json!([{"loc": [field], "msg": msg, "type": "value_error"}]),
        );
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            message,
            code: Some("VALIDATION_ERROR".to_string()),
            extra,
        }
    }

    pub fn too_many_requests(
        message: impl Into<String>,
        code: impl Into<String>,
        retry_after: i64,
    ) -> Self {
        Self::new(StatusCode::TOO_MANY_REQUESTS, message, code)
            .with_extra("retry_after", json!(retry_after))
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, message, "INTERNAL_ERROR")
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let mut body = Map::new();
        body.insert("detail".to_string(), Value::String(self.message));
        if let Some(code) = self.code {
            body.insert("code".to_string(), Value::String(code));
        }
        for (k, v) in self.extra {
            if k != "detail" {
                body.insert(k, v);
            }
        }
        (self.status, Json(Value::Object(body))).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        tracing::error!("Database error: {err:?}");
        Self::internal("Error interno de base de datos.")
    }
}

/// Custom JSON extractor that returns HTTP 422 with `{detail, code: "VALIDATION_ERROR", errors}`
/// matching FastAPI's RequestValidationError contract.
pub struct JsonBody<T>(pub T);

impl<S, T> FromRequest<S> for JsonBody<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(JsonBody(value)),
            Err(rejection) => {
                let msg = match rejection {
                    JsonRejection::JsonDataError(err) => err.body_text(),
                    JsonRejection::JsonSyntaxError(err) => err.body_text(),
                    JsonRejection::MissingJsonContentType(err) => err.body_text(),
                    JsonRejection::BytesRejection(err) => err.body_text(),
                    other => other.body_text(),
                };
                Err(AppError::validation("body", &msg))
            }
        }
    }
}

/// Custom Query extractor returning 422 JSON `{detail, code: "VALIDATION_ERROR"}`.
pub struct QueryParams<T>(pub T);

impl<S, T> FromRequestParts<S> for QueryParams<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(value)) => Ok(QueryParams(value)),
            Err(rejection) => {
                let msg = match rejection {
                    QueryRejection::FailedToDeserializeQueryString(e) => e.body_text(),
                    other => other.body_text(),
                };
                Err(AppError::validation("query", &msg))
            }
        }
    }
}

/// Custom Path extractor returning 422 JSON `{detail, code: "VALIDATION_ERROR"}`.
pub struct PathParam<T>(pub T);

impl<S, T> FromRequestParts<S> for PathParam<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Path::<T>::from_request_parts(parts, state).await {
            Ok(Path(value)) => Ok(PathParam(value)),
            Err(rejection) => {
                let msg = match rejection {
                    PathRejection::FailedToDeserializePathParams(e) => e.body_text(),
                    other => other.body_text(),
                };
                Err(AppError::validation("path", &msg))
            }
        }
    }
}
