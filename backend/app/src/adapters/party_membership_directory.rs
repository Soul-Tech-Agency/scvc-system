use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct PartyMembershipDirectory {
    pool: PgPool,
}

impl PartyMembershipDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn allows(membership: Option<party::Membership>, permission: &str) -> bool {
    membership.is_some_and(|m| m.owner || m.permissions.contains(permission))
}

#[async_trait]
impl inventory::MembershipDirectory for PartyMembershipDirectory {
    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        Ok(allows(
            party::find_membership(&self.pool, company_id, user_id).await?,
            permission,
        ))
    }
}

#[async_trait]
impl weighing::MembershipDirectory for PartyMembershipDirectory {
    async fn allows(
        &self,
        company_id: Uuid,
        user_id: Uuid,
        permission: &str,
    ) -> Result<bool, UseCaseError> {
        Ok(allows(
            party::find_membership(&self.pool, company_id, user_id).await?,
            permission,
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::value_objects::CompanyKind;

    use super::*;

    fn membership(owner: bool, permissions: &[&str]) -> party::Membership {
        party::Membership {
            owner,
            permissions: permissions
                .iter()
                .map(|p| p.to_string())
                .collect::<BTreeSet<_>>(),
            kind: CompanyKind::Farm,
        }
    }

    #[test]
    fn an_owner_is_allowed_everything() {
        assert!(allows(Some(membership(true, &[])), "movement:create"));
    }

    #[test]
    fn a_restricted_member_needs_the_permission() {
        assert!(allows(
            Some(membership(false, &["movement:create"])),
            "movement:create"
        ));
        assert!(!allows(
            Some(membership(false, &["movement:read"])),
            "movement:create"
        ));
    }

    #[test]
    fn a_non_member_is_not_allowed() {
        assert!(!allows(None, "movement:read"));
    }
}
