pub mod get;
pub mod list;
pub mod purge_of_company;
pub mod register;
pub mod remove;
pub mod revoke_of_company;
pub mod update;

use std::collections::BTreeSet;

use serde_json::json;
use shared_kernel::value_objects::{IMPLIED_PERMISSIONS, Permission, effective_codes};
use shared_kernel::{Actor, DomainError, UseCaseError};

use crate::application::usecases::conflict;
use crate::enterprise::entities::integration_key::IntegrationKey;

const SEND_TICKETS: &str = "ticket:create";
const APPROVE_TICKETS: &str = "manual_ticket:manage";
const ONLY_AN_APPROVER_GIVES_IT: &str = "Um ticket enviado por uma chave entra no estoque sem aprovação. Por isso, só um dono ou quem aprova ticket manual pode dar a uma chave a permissão \"Criar\" em Tickets.";

fn key_json(key: &IntegrationKey) -> serde_json::Value {
    json!({
        "id": key.id(),
        "company_id": key.company_id(),
        "name": key.name(),
        "permissions": key.permissions().iter().map(Permission::as_str).collect::<Vec<_>>(),
        "created_by": key.created_by(),
        "created_at": key.created_at(),
        "revoked_at": key.revoked_at(),
    })
}

fn permissions_from(
    values: &[String],
    catalog: &[&str],
) -> Result<BTreeSet<Permission>, DomainError> {
    values
        .iter()
        .map(|value| Permission::new(value, catalog))
        .collect()
}

/// The member holds every permission of the key and everything they imply (#158). Sending tickets
/// asks for more, because a key's ticket never waits for approval: only who approves gives it.
/// `previous` is the key before the change, so a key that already sends them can still be renamed
/// or narrowed by who doesn't, and one that already showed the pay by who doesn't see it.
fn require_held(
    actor: &Actor,
    previous: Option<&IntegrationKey>,
    key: &IntegrationKey,
) -> Result<(), UseCaseError> {
    let codes: Vec<&str> = key.permissions().iter().map(Permission::as_str).collect();
    if !codes.iter().all(|code| actor.has(code))
        || !effective_codes(&codes, IMPLIED_PERMISSIONS)
            .iter()
            .all(|code| actor.has(code))
    {
        return Err(UseCaseError::Forbidden("integration_key:permissions"));
    }
    actor.require_pay_to_open(previous.map(IntegrationKey::permissions), key.permissions())?;
    if sends_tickets(key) && !previous.is_some_and(sends_tickets) && !actor.has(APPROVE_TICKETS) {
        return Err(UseCaseError::ForbiddenBecause {
            permission: APPROVE_TICKETS,
            message: ONLY_AN_APPROVER_GIVES_IT.to_string(),
        });
    }
    Ok(())
}

fn sends_tickets(key: &IntegrationKey) -> bool {
    key.permissions()
        .iter()
        .any(|permission| permission.as_str() == SEND_TICKETS)
}

fn name_in_use() -> UseCaseError {
    conflict(
        "integration_key_name_in_use",
        "Já existe uma chave de integração com este nome nesta companhia.",
    )
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{CATALOG, key, owner, restricted};

    #[test]
    fn the_audited_key_never_carries_the_secret_its_hash_or_its_last_characters() {
        let key = key(Uuid::now_v7(), "Balança", &["ticket:create"]);
        let json = key_json(&key).to_string();

        assert!(!json.contains(key.secret_hash().as_str()));
        assert!(!json.contains("last_four"));
        assert!(!json.contains("secret"));
    }

    #[test]
    fn permissions_must_be_in_the_catalog() {
        assert!(permissions_from(&["ticket:create".to_string()], CATALOG).is_ok());
        assert!(matches!(
            permissions_from(&["boat:create".to_string()], CATALOG),
            Err(DomainError::Invalid {
                field: "permission",
                ..
            })
        ));
    }

    #[test]
    fn repeated_permissions_count_once() {
        let permissions = permissions_from(
            &["ticket:create".to_string(), "ticket:create".to_string()],
            CATALOG,
        )
        .unwrap();

        assert_eq!(permissions.len(), 1);
    }

    #[test]
    fn a_restricted_member_holds_a_key_only_with_all_of_its_permissions() {
        let company_id = Uuid::now_v7();
        let key = key(company_id, "ERP", &["partner:read", "ticket:read"]);

        assert!(require_held(&owner(company_id), None, &key).is_ok());
        assert!(
            require_held(
                &restricted(company_id, &["partner:read", "ticket:read"]),
                None,
                &key
            )
            .is_ok()
        );
        assert!(matches!(
            require_held(&restricted(company_id, &["ticket:read"]), None, &key),
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
