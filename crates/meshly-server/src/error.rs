use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use meshly_core::StoreError;
use meshly_protocol::ApiError;

#[derive(Debug)]
pub struct ApiErr(pub StatusCode, pub String);

impl ApiErr {
    pub fn bad_request(msg: impl Into<String>) -> Self {
        ApiErr(StatusCode::BAD_REQUEST, msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        ApiErr(StatusCode::NOT_FOUND, msg.into())
    }
    pub fn unauthorized() -> Self {
        ApiErr(StatusCode::UNAUTHORIZED, "missing or invalid token".into())
    }
    pub fn forbidden() -> Self {
        ApiErr(
            StatusCode::FORBIDDEN,
            "this endpoint needs the admin token of this machine".into(),
        )
    }
}

impl From<StoreError> for ApiErr {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::NotFound => ApiErr::not_found("not found"),
            other => {
                tracing::error!("store error: {other}");
                ApiErr(StatusCode::INTERNAL_SERVER_ERROR, other.to_string())
            }
        }
    }
}

impl IntoResponse for ApiErr {
    fn into_response(self) -> Response {
        (self.0, Json(ApiError { error: self.1 })).into_response()
    }
}

pub type ApiResult<T> = Result<T, ApiErr>;
