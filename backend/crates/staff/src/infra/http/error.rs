use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use shared_kernel::UseCaseError;

use crate::application::usecases::salary::access;

/// The `reason` of a 403 caused by the salary's finance permissions, so the screen can
/// tell it apart from any other `forbidden` (the house body plus one extra key; the
/// shared `ErrorDetail` doesn't name permissions).
pub const SALARY_PERMISSION_REASON: &str = "salary_permission";
const FORBIDDEN_MESSAGE: &str = "Você não tem permissão para esta ação.";

/// The error of the routes that touch the salary: a `UseCaseError` as everywhere, except
/// a 403 for a finance permission, which carries `reason: "salary_permission"`.
pub struct StaffError(pub UseCaseError);

impl From<UseCaseError> for StaffError {
    fn from(error: UseCaseError) -> Self {
        Self(error)
    }
}

impl IntoResponse for StaffError {
    fn into_response(self) -> Response {
        match self.0 {
            UseCaseError::Forbidden(permission) if access::WRITE.contains(&permission) => (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "error": {
                        "code": "forbidden",
                        "message": FORBIDDEN_MESSAGE,
                        "reason": SALARY_PERMISSION_REASON,
                    }
                })),
            )
                .into_response(),
            other => other.into_response(),
        }
    }
}
