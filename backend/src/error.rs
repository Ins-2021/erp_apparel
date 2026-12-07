use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

/// 统一业务错误。响应体形如 `{ "code": "...", "message": "..." }`。
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Unprocessable(String),
    #[error("{0}")]
    PasswordChangeRequired(String),
    #[error("{0}")]
    IdempotentReplay(String),
    #[error("数据库错误: {0}")]
    Db(#[from] sqlx::Error),
    #[error("缓存错误: {0}")]
    Redis(#[from] redis::RedisError),
    #[error("内部错误: {0}")]
    Internal(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            AppError::BadRequest(_) => "BAD_REQUEST",
            AppError::Unauthorized(_) => "UNAUTHORIZED",
            AppError::Forbidden(_) => "FORBIDDEN",
            AppError::NotFound(_) => "NOT_FOUND",
            AppError::Conflict(_) => "CONFLICT",
            AppError::Unprocessable(_) => "UNPROCESSABLE",
            AppError::PasswordChangeRequired(_) => "PASSWORD_CHANGE_REQUIRED",
            AppError::IdempotentReplay(_) => "IDEMPOTENT_REPLAY",
            AppError::Db(_) => "DB_ERROR",
            AppError::Redis(_) => "CACHE_ERROR",
            AppError::Internal(_) => "INTERNAL_ERROR",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            AppError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AppError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            AppError::Forbidden(_) => StatusCode::FORBIDDEN,
            AppError::NotFound(_) => StatusCode::NOT_FOUND,
            AppError::Conflict(_) => StatusCode::CONFLICT,
            AppError::Unprocessable(_) => StatusCode::UNPROCESSABLE_ENTITY,
            AppError::PasswordChangeRequired(_) => StatusCode::FORBIDDEN,
            AppError::IdempotentReplay(_) => StatusCode::CONFLICT,
            AppError::Db(_) | AppError::Redis(_) | AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        let code = self.code();
        // 绝不把数据库/内部细节原样外泄给客户端
        let message = match &self {
            AppError::Db(_) => "数据访问失败".to_string(),
            AppError::Redis(_) => "缓存访问失败".to_string(),
            AppError::Internal(msg) => msg.clone(),
            _ => self.to_string(),
        };
        if status == StatusCode::INTERNAL_SERVER_ERROR {
            tracing::error!(error = %self, "请求处理失败");
        }
        (status, Json(json!({ "code": code, "message": message }))).into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// 便捷构造函数
pub fn bad_request(msg: impl Into<String>) -> AppError {
    AppError::BadRequest(msg.into())
}
pub fn forbidden(msg: impl Into<String>) -> AppError {
    AppError::Forbidden(msg.into())
}
pub fn not_found(msg: impl Into<String>) -> AppError {
    AppError::NotFound(msg.into())
}
pub fn conflict(msg: impl Into<String>) -> AppError {
    AppError::Conflict(msg.into())
}
pub fn unprocessable(msg: impl Into<String>) -> AppError {
    AppError::Unprocessable(msg.into())
}
pub fn internal(msg: impl Into<String>) -> AppError {
    AppError::Internal(msg.into())
}
