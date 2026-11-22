pub(crate) mod confirm_user_purge;
pub(crate) mod register;
pub(crate) mod send_sign_up_code;
pub(crate) mod send_user_purge_code;

use chrono::{Duration, Utc};
use serde_json::json;
use shared_kernel::events::{ActionPerformed, EventEnvelope, InboxEntry, LoginCodeRequested};
use shared_kernel::value_objects::{Channel, LoginCodePurpose};
use shared_kernel::{Caller, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::config::AuthConfig;
use crate::application::repositories::traits::login_code_repository::{
    LoginCodeRepository, SendLimit,
};
use crate::application::secrets::{generate_code, hash_code};
use crate::enterprise::entities::login_code::LoginCode;

pub(crate) const INVALID_CODE: &str = "invalid_code";
pub(crate) const INVALID_CODE_MESSAGE: &str = "Código inválido ou expirado.";
const MAX_PER_MINUTE: i64 = 1;
const MAX_PER_HOUR: i64 = 5;

pub(crate) fn invalid_code() -> UseCaseError {
    DomainError::rule(INVALID_CODE, INVALID_CODE_MESSAGE).into()
}

pub(crate) struct CodeOrder<'a> {
    pub user_id: Uuid,
    pub purpose: LoginCodePurpose,
    pub purge_request_id: Option<Uuid>,
    pub channel: Channel,
    pub destination: &'a str,
    pub inbox: Option<&'a InboxEntry>,
}

pub(crate) async fn issue_code(
    codes: &dyn LoginCodeRepository,
    config: &AuthConfig,
    caller: &Caller,
    order: CodeOrder<'_>,
) -> Result<bool, UseCaseError> {
    let now = Utc::now();
    let limits = [
        SendLimit {
            since: now - Duration::minutes(1),
            max: MAX_PER_MINUTE,
        },
        SendLimit {
            since: now - Duration::hours(1),
            max: MAX_PER_HOUR,
        },
    ];
    for limit in &limits {
        if codes.count_since(order.destination, limit.since).await? >= limit.max {
            if let Some(inbox) = order.inbox {
                codes.record_inbox(inbox).await?;
            }
            return Ok(false);
        }
    }

    let code = generate_code()?;
    let login_code = LoginCode::new(
        order.user_id,
        order.purpose,
        order.purge_request_id,
        order.channel,
        order.destination.to_string(),
        hash_code(config.code_secret(), &code)?,
        now,
    )?;
    let event = EventEnvelope::new(
        caller,
        &LoginCodeRequested {
            user_id: login_code.user_id(),
            purpose: login_code.purpose(),
            channel: login_code.channel(),
            destination: login_code.destination().to_string(),
            code: code.clone(),
            expires_at: login_code.expires_at(),
        },
    );
    let action = ActionPerformed::new(
        caller,
        "auth.login_code.register",
        "login_code",
        login_code.id(),
    )
    .after(json!({
        "id": login_code.id(),
        "user_id": login_code.user_id(),
        "purpose": login_code.purpose().as_str(),
        "channel": login_code.channel().as_str(),
        "destination": login_code.destination(),
        "expires_at": login_code.expires_at(),
        "created_at": login_code.created_at(),
    }))
    .personal_fields(["/destination"])
    .subject_ids([login_code.user_id()]);

    let saved = codes
        .register(&login_code, &action, &[event], order.inbox, &limits)
        .await?;
    if saved && config.log_codes() {
        tracing::info!(
            user_id = %login_code.user_id(),
            purpose = login_code.purpose().as_str(),
            code = %code,
            "login code issued (development only)"
        );
    }
    Ok(saved)
}

#[cfg(test)]
pub(crate) mod test_support {
    use shared_kernel::events::{EventEnvelope, LoginCodeRequested};

    use crate::application::config::AuthConfig;

    pub(crate) fn config() -> AuthConfig {
        AuthConfig::new(b"0123456789abcdef0123456789abcdef".to_vec(), false).unwrap()
    }

    pub(crate) fn sent_codes(events: &[EventEnvelope]) -> Vec<LoginCodeRequested> {
        events
            .iter()
            .filter(|event| event.event_type == "LoginCodeRequested")
            .map(|event| event.decode::<LoginCodeRequested>().unwrap())
            .collect()
    }
}
