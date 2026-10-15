use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::{Caller, UseCaseError};
use utoipa::ToSchema;

use super::AuthState;
use crate::application::usecases::login_code::register::RegisterLoginCodeRequest;
use crate::infra::log_code;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterLoginCodeBody {
    #[schema(example = "ana@example.com")]
    contact: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CodeRequestedData {
    #[schema(example = "accepted")]
    status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CodeRequestedBody {
    data: CodeRequestedData,
}

#[utoipa::path(
    post,
    path = "/auth/codes",
    tag = "auth",
    request_body(
        content = RegisterLoginCodeBody,
        description = "The e-mail or the phone of the user; the code goes by e-mail to an e-mail and by WhatsApp to a phone"
    ),
    responses(
        (status = 202, description = "Always the same answer, whether the contact belongs to a user or not, and whether a code was sent or the limits of 1 per minute and 5 per hour per contact held it back", body = CodeRequestedBody),
        (status = 400, description = "Malformed request (`bad_request`)", body = ErrorBody),
        (status = 401, description = "A `session` cookie or a key that does not authenticate (`unauthenticated`); a stale cookie is also cleared", body = ErrorBody),
        (status = 403, description = "Sent with the `session` cookie from an `Origin` that is not allowed (`forbidden`)", body = ErrorBody),
        (status = 422, description = "Not an e-mail or a phone (`invalid`, with `field`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn register(
    State(usecases): AuthState,
    caller: Caller,
    ApiJson(body): ApiJson<RegisterLoginCodeBody>,
) -> Result<(StatusCode, Json<CodeRequestedBody>), UseCaseError> {
    let response = usecases
        .register_login_code
        .handle(
            &caller,
            RegisterLoginCodeRequest {
                contact: body.contact,
            },
        )
        .await?;
    log_code(&usecases.settings, response.data.as_ref());

    Ok((
        StatusCode::ACCEPTED,
        Json(CodeRequestedBody {
            data: CodeRequestedData {
                status: "accepted".to_string(),
            },
        }),
    ))
}
