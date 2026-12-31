pub mod get;
pub mod list;
pub mod purge_of_company;
pub mod register;
pub mod remove;
pub mod revoke_of_company;
pub mod update;

use std::collections::BTreeSet;

use serde_json::json;
use shared_kernel::value_objects::Permission;
use shared_kernel::{Actor, DomainError, UseCaseError};

use crate::application::usecases::conflict;
use crate::enterprise::entities::integration_key::IntegrationKey;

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

fn require_held(actor: &Actor, key: &IntegrationKey) -> Result<(), UseCaseError> {
    if key
        .permissions()
        .iter()
        .all(|permission| actor.has(permission.as_str()))
    {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("integration_key:permissions"))
    }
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
        let key = key(company_id, "Balança", &["ticket:create", "ticket:read"]);

        assert!(require_held(&owner(company_id), &key).is_ok());
        assert!(
            require_held(
                &restricted(company_id, &["ticket:create", "ticket:read"]),
                &key
            )
            .is_ok()
        );
        assert!(matches!(
            require_held(&restricted(company_id, &["ticket:create"]), &key),
            Err(UseCaseError::Forbidden(_))
        ));
    }
}
