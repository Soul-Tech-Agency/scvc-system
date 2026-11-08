pub mod approval;
pub mod claim_confirmed_item;
pub mod clean_up;
pub mod decide;
pub mod finish_confirmed_item;
pub mod get_authorization;
pub mod issue_confirmation;
pub mod list_connections;
pub mod purge_of;
pub mod remove_company;
pub mod remove_connection;
pub mod revoke_of;
pub mod revoke_token;
pub mod start_authorization;
pub mod token;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{DomainError, Origin, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::assistant_repository::{
    AssistantRepository, RowRemoval,
};
use crate::enterprise::entities::assistant_connection::{
    AssistantConnection, CompanyRemoval, CompanyRemovalReason, RevokeReason,
};
use crate::enterprise::value_objects::redirect_allow_list::RedirectAllowList;

pub const CONSENT_PATH: &str = "/conectar-assistente";

#[derive(Debug, Clone)]
pub struct AssistantPolicy {
    pub issuer: String,
    pub app_url: String,
    pub resource: String,
    pub redirects: RedirectAllowList,
    pub multi_company: bool,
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

fn per_company(
    origin: &impl Origin,
    action: &str,
    connection: &AssistantConnection,
    after: Option<Value>,
) -> Vec<ActionPerformed> {
    let base = ActionPerformed::new(origin, action, "assistant_connection", connection.id)
        .subject_ids([connection.user_id]);
    let base = match after {
        Some(after) => base.after(after),
        None => base,
    };
    let companies: Vec<Option<Uuid>> = connection
        .active_companies()
        .map(|company| Some(company.company_id))
        .collect();
    let companies = if companies.is_empty() {
        vec![None]
    } else {
        companies
    };
    companies
        .into_iter()
        .map(|company_id| ActionPerformed {
            company_id,
            ..base.clone()
        })
        .collect()
}

async fn revoke(
    repository: &dyn AssistantRepository,
    origin: &impl Origin,
    action: &str,
    connection: &AssistantConnection,
    reason: RevokeReason,
    now: DateTime<Utc>,
) -> Result<bool, UseCaseError> {
    let actions = per_company(
        origin,
        action,
        connection,
        Some(json!({ "reason": reason.as_str() })),
    );
    let mut revoked = connection.clone();
    if !revoked.revoke(reason, now) {
        return Ok(false);
    }
    Ok(repository.revoke_connection(&revoked, &actions).await?)
}

async fn remove_row(
    repository: &dyn AssistantRepository,
    origin: &impl Origin,
    connection: &AssistantConnection,
    removal: RowRemoval,
) -> Result<CompanyRemoval, UseCaseError> {
    let Some(row) = connection
        .companies
        .iter()
        .find(|company| company.id == removal.row_id)
    else {
        return Ok(CompanyRemoval::NotActive);
    };
    let action = |name: &str, after: Value| ActionPerformed {
        company_id: Some(row.company_id),
        ..ActionPerformed::new(origin, name, "assistant_connection", connection.id)
            .after(after)
            .subject_ids([connection.user_id])
    };
    let remove_action = action(
        "auth.assistant_connection.remove_company",
        json!({ "row_id": row.id, "reason": removal.reason.as_str() }),
    );
    let revoke_action = action(
        "auth.assistant_connection.revoke",
        json!({ "reason": RevokeReason::NoCompany.as_str() }),
    );
    Ok(repository
        .remove_company(&removal, &remove_action, &revoke_action)
        .await?)
}

fn definitive_removal(
    companies: &[crate::application::ports::assistant_companies::AssistantCompany],
    company_id: Uuid,
) -> Option<CompanyRemovalReason> {
    match companies
        .iter()
        .find(|company| company.company_id == company_id)
    {
        None => Some(CompanyRemovalReason::MembershipLost),
        Some(company) if !company.assistant_enabled => Some(CompanyRemovalReason::CompanyDisabled),
        Some(_) => None,
    }
}
