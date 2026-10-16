pub mod confirm_company_purge;
pub mod confirm_contact_change;
pub mod register;
pub mod send_company_purge_code;
pub mod send_contact_change_code;
pub mod send_sign_up_code;

use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry, LoginCodeRequested};
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{Caller, DomainError, UseCaseError};
use uuid::Uuid;

use super::random_code;
use crate::application::repositories::traits::login_code_repository::{Issue, LoginCodeRepository};
use crate::enterprise::entities::login_code::{LoginCode, SEND_LIMITS, invalid_code};
use crate::enterprise::value_objects::login_code::code::Code;
use crate::enterprise::value_objects::login_code::code_secret::CodeSecret;

pub const PERSONAL_FIELDS: [&str; 1] = ["/destination"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuedCode {
    pub login_code: LoginCode,
    pub code: Code,
}

pub fn too_many_attempts() -> UseCaseError {
    DomainError::Rule {
        code: "too_many_attempts",
        message: "Muitas tentativas. Tente de novo mais tarde.".to_string(),
    }
    .into()
}

async fn without_code(repository: &dyn LoginCodeRepository, user_id: Uuid) -> UseCaseError {
    match repository.capped(user_id, &SEND_LIMITS).await {
        Ok(true) => too_many_attempts(),
        Ok(false) => invalid_code().into(),
        Err(error) => error.into(),
    }
}

pub fn login_code_json(code: &LoginCode) -> serde_json::Value {
    json!({
        "id": code.id(),
        "user_id": code.user_id(),
        "purpose": code.purpose().as_str(),
        "purge_request_id": code.purge_request_id(),
        "channel": code.channel().as_str(),
        "destination": code.destination(),
        "attempts": code.attempts(),
        "expires_at": code.expires_at(),
        "used_at": code.used_at(),
        "created_at": code.created_at(),
    })
}

struct CodeOrder<'a> {
    action: &'static str,
    user_id: Uuid,
    purpose: LoginCodePurpose,
    purge_request_id: Option<Uuid>,
    channel: Channel,
    destination: &'a str,
    requested_at: Option<DateTime<Utc>>,
    inbox: Option<&'a InboxEntry>,
}

async fn issue(
    repository: &dyn LoginCodeRepository,
    secret: &CodeSecret,
    caller: &Caller,
    order: CodeOrder<'_>,
) -> Result<Option<IssuedCode>, UseCaseError> {
    let code = random_code()?;
    let login_code = LoginCode::new(
        order.user_id,
        order.purpose,
        order.purge_request_id,
        order.channel,
        order.destination,
        secret.hash(&code),
    )?;
    let login_code = match order.requested_at {
        Some(at) => login_code.requested_at(at),
        None => login_code,
    };
    let action = ActionPerformed::new(caller, order.action, "login_code", login_code.id())
        .after(login_code_json(&login_code))
        .personal_fields(PERSONAL_FIELDS)
        .subject_ids([login_code.user_id()]);
    let event = EventEnvelope::new(
        caller,
        &LoginCodeRequested {
            user_id: login_code.user_id(),
            purpose: login_code.purpose(),
            channel: login_code.channel(),
            destination: login_code.destination().to_string(),
            code: code.as_str().to_string(),
            expires_at: login_code.expires_at(),
        },
    );

    match repository
        .issue(&login_code, &SEND_LIMITS, &action, &[event], order.inbox)
        .await?
    {
        Issue::Issued => Ok(Some(IssuedCode { login_code, code })),
        Issue::Limited | Issue::AlreadyProcessed => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::code_secret;

    fn login_code() -> LoginCode {
        LoginCode::new(
            Uuid::now_v7(),
            LoginCodePurpose::Login,
            None,
            Channel::Email,
            "ana@example.com",
            code_secret().hash(&Code::parse("123456").unwrap()),
        )
        .unwrap()
    }

    #[test]
    fn every_personal_field_points_to_a_value_of_the_audited_code() {
        let json = login_code_json(&login_code());

        for pointer in PERSONAL_FIELDS {
            assert!(
                json.pointer(pointer).is_some_and(|value| value.is_string()),
                "{pointer}"
            );
        }
    }

    #[test]
    fn too_many_attempts_is_a_rule_with_a_pt_br_message() {
        match too_many_attempts() {
            UseCaseError::Domain(DomainError::Rule { code, message }) => {
                assert_eq!(code, "too_many_attempts");
                assert_eq!(message, "Muitas tentativas. Tente de novo mais tarde.");
            }
            other => panic!("expected a rule, got {other:?}"),
        }
    }

    #[test]
    fn the_audited_code_never_carries_the_code_or_its_hash() {
        let code = login_code();
        let json = login_code_json(&code).to_string();

        assert!(!json.contains("123456"));
        assert!(!json.contains(code.code_hash()));
        assert!(!json.contains("code_hash"));
    }
}
