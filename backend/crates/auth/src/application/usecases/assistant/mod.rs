pub mod claim_confirmed_item;
pub mod clean_up;
pub mod decide;
pub mod finish_confirmed_item;
pub mod get_authorization;
pub mod issue_confirmation;
pub mod list_connections;
pub mod purge_of;
pub mod remove_connection;
pub mod revoke_of;
pub mod revoke_token;
pub mod start_authorization;
pub mod token;

use crate::application::repositories::traits::assistant_repository::AssistantRepository;
use crate::enterprise::entities::assistant_connection::AssistantConnection;
use crate::enterprise::value_objects::redirect_allow_list::RedirectAllowList;
use chrono::{DateTime, Utc};
use serde_json::json;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, DomainError, UseCaseError};

pub const CONSENT_PATH: &str = "/conectar-assistente";

#[derive(Debug, Clone)]
pub struct AssistantPolicy {
    pub issuer: String,
    pub app_url: String,
    pub resource: String,
    pub redirects: RedirectAllowList,
}

fn query(pairs: &[(&str, &str)]) -> String {
    serde_urlencoded::to_string(pairs).unwrap_or_default()
}

fn redirect(uri: &str, pairs: &[(&str, &str)]) -> String {
    let separator = if uri.contains('?') { '&' } else { '?' };
    format!("{uri}{separator}{}", query(pairs))
}

fn invalid_grant() -> UseCaseError {
    UseCaseError::Domain(DomainError::Rule {
        code: "invalid_grant",
        message: "A autorização do assistente não vale mais. Conecte de novo.".to_string(),
    })
}

fn invalid_request(field: &'static str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Invalid {
        field,
        message: "Pedido do assistente inválido.".to_string(),
    })
}

async fn revoke(
    repository: &dyn AssistantRepository,
    caller: &Caller,
    connection: &AssistantConnection,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<(), UseCaseError> {
    let action = ActionPerformed {
        company_id: Some(connection.company_id),
        subject_ids: vec![connection.user_id],
        ..ActionPerformed::new(
            caller,
            "auth.assistant_connection.revoke",
            "assistant_connection",
            connection.id,
        )
        .after(json!({ "reason": reason }))
    };
    repository
        .revoke_connection(connection.id, now, &action)
        .await?;
    Ok(())
}
