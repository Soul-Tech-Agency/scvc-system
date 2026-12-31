use std::fmt;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use shared_kernel::http::{ApiJson, ErrorBody};
use shared_kernel::value_objects::Channel;
use shared_kernel::{Caller, UseCaseError};
use utoipa::ToSchema;
use uuid::Uuid;

use super::session::device_of;
use super::{AuthState, ClientIp, CurrentSession, REDACTED};
use crate::application::usecases::login_code::confirm_company_purge::ConfirmCompanyPurgeRequest;
use crate::application::usecases::login_code::confirm_contact_change::{
    ConfirmContactChangeRequest, NewContact,
};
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

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmEmailBody {
    #[schema(example = "nova@example.com")]
    email: String,
    #[schema(example = "012345")]
    code: String,
}

impl fmt::Debug for ConfirmEmailBody {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConfirmEmailBody")
            .field("code", &REDACTED)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmPhoneBody {
    #[schema(example = "(14) 97777-6666")]
    phone: String,
    #[schema(example = "012345")]
    code: String,
}

impl fmt::Debug for ConfirmPhoneBody {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConfirmPhoneBody")
            .field("code", &REDACTED)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum ConfirmContactChangeBody {
    Email(ConfirmEmailBody),
    Phone(ConfirmPhoneBody),
}

impl ConfirmContactChangeBody {
    fn into_parts(self) -> (NewContact, String) {
        match self {
            ConfirmContactChangeBody::Email(body) => (NewContact::Email(body.email), body.code),
            ConfirmContactChangeBody::Phone(body) => (NewContact::Phone(body.phone), body.code),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfirmedContactChangeData {
    channel: Channel,
    #[schema(example = "nova@example.com")]
    destination: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfirmedContactChangeBody {
    data: ConfirmedContactChangeData,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfirmCompanyPurgeBody {
    purge_request_id: Uuid,
    #[schema(example = "012345")]
    code: String,
}

impl fmt::Debug for ConfirmCompanyPurgeBody {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConfirmCompanyPurgeBody")
            .field("purge_request_id", &self.purge_request_id)
            .field("code", &REDACTED)
            .finish()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfirmedCompanyPurgeData {
    purge_request_id: Uuid,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ConfirmedCompanyPurgeBody {
    data: ConfirmedCompanyPurgeData,
}

#[utoipa::path(
    post,
    path = "/auth/codes",
    operation_id = "auth_login_code_register",
    tag = "auth",
    request_body(
        content = RegisterLoginCodeBody,
        description = "The e-mail or the phone of the user; the code goes by e-mail to an e-mail and by WhatsApp to a phone"
    ),
    responses(
        (status = 202, description = "Always the same answer, whether the contact belongs to a user or not, and whether a code was sent or the limits of 1 per minute and 5 per hour per contact, or of 20 codes or 20 wrong tries per user in 24 hours, or, for an account not confirmed yet, of 100 codes per hour and 300 per day by the same channel in the whole system, held it back", body = CodeRequestedBody),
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
    client_ip: Option<Extension<ClientIp>>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<RegisterLoginCodeBody>,
) -> Result<(StatusCode, Json<CodeRequestedBody>), UseCaseError> {
    let response = usecases
        .register_login_code
        .handle(
            &caller,
            RegisterLoginCodeRequest {
                contact: body.contact,
                ip: client_ip.map(|Extension(ClientIp(ip))| ip.to_string()),
                device: device_of(&headers),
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

#[utoipa::path(
    post,
    path = "/auth/contact-changes",
    operation_id = "auth_login_code_confirm_contact_change",
    tag = "auth",
    security(("session" = [])),
    request_body(
        content = ConfirmContactChangeBody,
        description = "The new contact, as `email` or `phone` (the one asked in `POST /me/contact-changes`), and the 6-digit code sent to it"
    ),
    responses(
        (status = 200, description = "The code matched: every other session of the user ended, the one of this request stays, and the new contact replaces the old one in the profile (`GET /me`) a moment later. It doesn't when the contact was taken by another account meanwhile, or a newer request replaced this one", body = ConfirmedContactChangeBody),
        (status = 400, description = "Malformed request, neither or both of `email` and `phone`, or an unknown field (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in with a session (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`), or the `Origin` is not allowed (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A wrong, expired, used, or replaced code, or a contact the code was not sent to (`invalid_code`); five wrong tries invalidate the code. Or not a valid e-mail or phone (`invalid`, with `field` `email` or `phone`)", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`), or the user made 20 wrong tries in 24 hours, or got 20 codes in 24 hours and has no code for this contact (`too_many_attempts`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn confirm_contact_change(
    State(usecases): AuthState,
    caller: Caller,
    current: Option<Extension<CurrentSession>>,
    client_ip: Option<Extension<ClientIp>>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<ConfirmContactChangeBody>,
) -> Result<Json<ConfirmedContactChangeBody>, UseCaseError> {
    caller.require_user()?;
    let Some(Extension(CurrentSession(current_session_id))) = current else {
        return Err(UseCaseError::Unauthenticated);
    };
    let (contact, code) = body.into_parts();
    let response = usecases
        .confirm_contact_change
        .handle(
            &caller,
            ConfirmContactChangeRequest {
                contact,
                code,
                current_session_id,
                ip: client_ip.map(|Extension(ClientIp(ip))| ip.to_string()),
                device: device_of(&headers),
            },
        )
        .await?;

    Ok(Json(ConfirmedContactChangeBody {
        data: ConfirmedContactChangeData {
            channel: response.data.channel(),
            destination: response.data.destination().to_string(),
        },
    }))
}

#[utoipa::path(
    post,
    path = "/auth/company-purge-confirmations",
    operation_id = "auth_login_code_confirm_company_purge",
    tag = "auth",
    security(("session" = [])),
    request_body(
        content = ConfirmCompanyPurgeBody,
        description = "The id of the purge request (answered by the request to purge the company) and the 6-digit code sent to the owner who asked"
    ),
    responses(
        (status = 200, description = "The code matched: the purge request is confirmed, and the company's purge is scheduled a moment later", body = ConfirmedCompanyPurgeBody),
        (status = 400, description = "Malformed request, or an unknown field (`bad_request`)", body = ErrorBody),
        (status = 401, description = "Not logged in (`unauthenticated`)", body = ErrorBody),
        (status = 403, description = "The caller is not a user (`forbidden`), or the `Origin` is not allowed (`forbidden`)", body = ErrorBody),
        (status = 422, description = "A wrong, expired, used, or replaced code, or a code of another request, of another user, or of another purpose (`invalid_code`); five wrong tries invalidate the code", body = ErrorBody),
        (status = 429, description = "Too many requests from this IP (`too_many_requests`), or the user made 20 wrong tries in 24 hours, or got 20 codes in 24 hours and has no code for this request (`too_many_attempts`)", body = ErrorBody),
        (status = 500, description = "Unexpected error (`internal`)", body = ErrorBody),
    )
)]
pub async fn confirm_company_purge(
    State(usecases): AuthState,
    caller: Caller,
    client_ip: Option<Extension<ClientIp>>,
    headers: HeaderMap,
    ApiJson(body): ApiJson<ConfirmCompanyPurgeBody>,
) -> Result<Json<ConfirmedCompanyPurgeBody>, UseCaseError> {
    let purge_request_id = body.purge_request_id;
    let response = usecases
        .confirm_company_purge
        .handle(
            &caller,
            ConfirmCompanyPurgeRequest {
                purge_request_id,
                code: body.code,
                ip: client_ip.map(|Extension(ClientIp(ip))| ip.to_string()),
                device: device_of(&headers),
            },
        )
        .await?;

    Ok(Json(ConfirmedCompanyPurgeBody {
        data: ConfirmedCompanyPurgeData {
            purge_request_id: response.data.purge_request_id().unwrap_or(purge_request_id),
        },
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_bodies_with_a_code_never_show_it_or_the_contact_in_debug() {
        let purge: ConfirmCompanyPurgeBody =
            serde_json::from_value(json!({ "purge_request_id": Uuid::now_v7(), "code": "012345" }))
                .unwrap();
        let email: ConfirmContactChangeBody =
            serde_json::from_value(json!({ "email": "nova@example.com", "code": "012345" }))
                .unwrap();
        let phone: ConfirmContactChangeBody =
            serde_json::from_value(json!({ "phone": "(14) 97777-6666", "code": "012345" }))
                .unwrap();

        for text in [
            format!("{purge:?}"),
            format!("{email:?}"),
            format!("{phone:?}"),
        ] {
            assert!(!text.contains("012345"), "{text}");
            assert!(text.contains("[redacted]"), "{text}");
            assert!(!text.contains("nova@example.com"), "{text}");
            assert!(!text.contains("97777-6666"), "{text}");
            assert!(!text.contains("977776666"), "{text}");
        }
        assert!(format!("{purge:?}").contains(&purge.purge_request_id.to_string()));
    }
}
