pub(crate) mod get;
pub(crate) mod list;
pub(crate) mod register;
pub(crate) mod remove;
pub(crate) mod revoke_company_keys;
pub(crate) mod update;

use serde_json::{Value, json};
use shared_kernel::value_objects::Permission;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};

use crate::enterprise::entities::integration_key::IntegrationKey;

pub(crate) fn name_in_use() -> UseCaseError {
    DomainError::rule("name_in_use", "Já existe uma chave com este nome.").into()
}

pub(crate) fn name_conflict(error: RepositoryError) -> UseCaseError {
    match error {
        RepositoryError::Conflict(constraint) if constraint == "integration_keys_name_key" => {
            name_in_use()
        }
        other => other.into(),
    }
}

pub(crate) fn parse_permissions(
    values: &[String],
    catalog: &[&'static str],
) -> Result<Vec<Permission>, DomainError> {
    values
        .iter()
        .map(|value| Permission::new(value, catalog))
        .collect()
}

pub(crate) fn require_grantable(
    actor: &Actor,
    permissions: &[Permission],
) -> Result<(), UseCaseError> {
    if permissions
        .iter()
        .all(|permission| actor.has(permission.as_str()))
    {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("permissions"))
    }
}

pub(crate) fn key_json(key: &IntegrationKey) -> Value {
    json!({
        "id": key.id(),
        "name": key.name(),
        "last_four": key.last_four(),
        "permissions": key.permissions().iter().map(|permission| permission.as_str()).collect::<Vec<_>>(),
        "created_by": key.created_by(),
        "created_at": key.created_at(),
        "revoked_at": key.revoked_at(),
    })
}

#[cfg(test)]
pub(crate) mod test_support {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use chrono::Utc;
    use shared_kernel::Actor;
    use shared_kernel::value_objects::{CompanyKind, Permission, PermissionKinds};
    use uuid::Uuid;

    use crate::enterprise::entities::integration_key::IntegrationKey;

    pub(crate) const CATALOG: &[&str] = &[
        "partner:create",
        "partner:read",
        "ticket:create",
        "integration_key:create",
        "integration_key:read",
        "integration_key:update",
        "integration_key:delete",
    ];

    pub(crate) fn catalog() -> Arc<[&'static str]> {
        CATALOG.into()
    }

    pub(crate) fn kinds() -> PermissionKinds {
        const BOTH: &[CompanyKind] = &[CompanyKind::Farm, CompanyKind::GrainMerchant];
        PermissionKinds::new(CATALOG.iter().map(|value| {
            if *value == "ticket:create" {
                (*value, &[CompanyKind::GrainMerchant][..])
            } else {
                (*value, BOTH)
            }
        }))
    }

    pub(crate) fn owner(company_id: Uuid) -> Actor {
        Actor::user(
            Some(Uuid::now_v7()),
            Uuid::now_v7(),
            company_id,
            true,
            BTreeSet::new(),
        )
    }

    pub(crate) fn restricted(company_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            Some(Uuid::now_v7()),
            Uuid::now_v7(),
            company_id,
            false,
            permissions.iter().map(|value| value.to_string()).collect(),
        )
    }

    pub(crate) fn key(company_id: Uuid, name: &str, permissions: &[&str]) -> IntegrationKey {
        IntegrationKey::new(
            company_id,
            name,
            "hash".into(),
            "abcd".into(),
            permissions
                .iter()
                .map(|value| Permission::new(value, CATALOG).unwrap())
                .collect(),
            Uuid::now_v7(),
            Utc::now(),
        )
        .unwrap()
    }
}
