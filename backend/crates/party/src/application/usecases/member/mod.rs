pub mod get;
pub mod list;
pub mod list_names;
pub mod purge;
pub mod register;
pub mod remove;
pub mod update;

use std::collections::BTreeSet;

use serde_json::json;
use shared_kernel::value_objects::Permission;
use shared_kernel::{Actor, DomainError, UseCaseError};

use crate::enterprise::entities::member::Member;

pub fn member_json(member: &Member) -> serde_json::Value {
    json!({
        "id": member.id(),
        "company_id": member.company_id(),
        "user_id": member.user_id(),
        "role": member.role().as_str(),
        "permissions": member
            .permissions()
            .iter()
            .map(Permission::as_str)
            .collect::<Vec<_>>(),
        "created_at": member.created_at(),
        "deleted_at": member.deleted_at(),
    })
}

fn parse_permissions(
    values: &[String],
    catalog: &[&str],
) -> Result<BTreeSet<Permission>, DomainError> {
    values
        .iter()
        .map(|value| Permission::new(value, catalog))
        .collect()
}

fn ensure_can_grant<'a>(
    actor: &Actor,
    mut granted: impl Iterator<Item = &'a Permission>,
) -> Result<(), UseCaseError> {
    if granted.all(|permission| actor.has(permission.as_str())) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("permission"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        CATALOG, ana, company_owned_by, owner_of, permissions, restricted_in,
    };
    use crate::enterprise::value_objects::member::role::Role;

    #[test]
    fn the_audited_member_lists_its_permissions_sorted() {
        let mut company = company_owned_by(uuid::Uuid::now_v7());
        let member = company
            .add_member(
                ana().id(),
                Role::Restricted,
                permissions(&["partner:read", "member:read"]),
            )
            .unwrap()
            .clone();

        let json = member_json(&member);

        assert_eq!(
            json["permissions"],
            serde_json::json!(["member:read", "partner:read"])
        );
        assert_eq!(json["role"], "restricted");
        assert!(json["deleted_at"].is_null());
    }

    #[test]
    fn parse_permissions_validates_every_value_against_the_catalog() {
        assert_eq!(
            parse_permissions(
                &["partner:read".to_string(), "partner:read".to_string()],
                CATALOG
            )
            .unwrap()
            .len(),
            1
        );
        assert!(parse_permissions(&["partner:purge".to_string()], CATALOG).is_err());
        assert!(parse_permissions(&["Partner:Read".to_string()], CATALOG).is_err());
        assert!(parse_permissions(&[], CATALOG).unwrap().is_empty());
    }

    #[test]
    fn ensure_can_grant_needs_every_permission_in_the_actors_hands() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let actor = restricted_in(&company, uuid::Uuid::now_v7(), &["partner:read"]);
        let both = permissions(&["partner:read", "partner:update"]);
        let one = permissions(&["partner:read"]);

        assert!(ensure_can_grant(&actor, one.iter()).is_ok());
        assert!(matches!(
            ensure_can_grant(&actor, both.iter()),
            Err(UseCaseError::Forbidden("permission"))
        ));
        assert!(ensure_can_grant(&actor, std::iter::empty()).is_ok());
        let owner = owner_of(&company, uuid::Uuid::now_v7());
        assert!(ensure_can_grant(&owner, both.iter()).is_ok());
    }
}
