//! Lỗi API theo RFC 9457 (`application/problem+json`), xem 04-API §1.3.

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct FieldError {
    pub field: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug)]
pub enum AppError {
    NotFound(String),
    Validation(Vec<FieldError>),
    DataUnavailable(String),
    Internal(anyhow::Error),
}

impl AppError {
    pub fn field(field: &str, code: &str, message: &str) -> Self {
        AppError::Validation(vec![FieldError {
            field: field.into(),
            code: code.into(),
            message: message.into(),
        }])
    }

    pub fn status(&self) -> StatusCode {
        match self {
            AppError::NotFound(_) => StatusCode::NOT_FOUND,
            AppError::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            AppError::DataUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Thông điệp ngắn bằng tiếng Việt cho người dùng.
    pub fn user_message(&self) -> String {
        match self {
            AppError::NotFound(what) => format!("Không tìm thấy {what}."),
            AppError::Validation(errs) => errs
                .iter()
                .map(|e| e.message.clone())
                .collect::<Vec<_>>()
                .join(" "),
            AppError::DataUnavailable(m) => m.clone(),
            AppError::Internal(_) => "Có lỗi hệ thống. Vui lòng thử lại sau.".into(),
        }
    }
}

#[derive(Serialize)]
struct Problem<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    title: &'a str,
    status: u16,
    code: &'a str,
    detail: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    errors: Vec<&'a FieldError>,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let AppError::Internal(e) = &self {
            tracing::error!(error = ?e, "lỗi nội bộ");
        }
        let status = self.status();
        let (kind, title, code) = match &self {
            AppError::NotFound(_) => ("/errors/not-found", "Không tìm thấy", "NOT_FOUND"),
            AppError::Validation(_) => (
                "/errors/validation",
                "Dữ liệu không hợp lệ",
                "VALIDATION_FAILED",
            ),
            AppError::DataUnavailable(_) => (
                "/errors/data-unavailable",
                "Chưa có dữ liệu",
                "DATA_UNAVAILABLE",
            ),
            AppError::Internal(_) => ("/errors/internal", "Lỗi hệ thống", "INTERNAL"),
        };
        let errors = match &self {
            AppError::Validation(v) => v.iter().collect(),
            _ => vec![],
        };
        let body = Problem {
            kind,
            title,
            status: status.as_u16(),
            code,
            detail: self.user_message(),
            errors,
        };
        let json = serde_json::to_vec(&body).unwrap_or_default();
        (
            status,
            [(header::CONTENT_TYPE, "application/problem+json")],
            json,
        )
            .into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        AppError::Internal(e.into())
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        AppError::Internal(e)
    }
}

pub type AppResult<T> = Result<T, AppError>;
