use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use shared_kernel::value_objects::Permission;
use uuid::Uuid;

use crate::enterprise::value_objects::Role;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Member {
    id: Uuid,
    company_id: Uuid,
    user_id: Uuid,
    role: Role,
    permissions: Vec<Permission>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

impl Member {
    pub(crate) fn new(
        company_id: Uuid,
        user_id: Uuid,
        role: Role,
        permissions: Vec<Permission>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            company_id,
            user_id,
            role,
            permissions: normalize(role, permissions),
            created_at: Utc::now(),
            deleted_at: None,
        }
    }

    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        user_id: Uuid,
        role: Role,
        permissions: Vec<Permission>,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            id,
            company_id,
            user_id,
            role,
            permissions: normalize(role, permissions),
            created_at,
            deleted_at,
        }
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub(crate) fn role(&self) -> Role {
        self.role
    }

    pub(crate) fn permissions(&self) -> &[Permission] {
        &self.permissions
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub(crate) fn is_active(&self) -> bool {
        self.deleted_at.is_none()
    }

    pub(crate) fn is_active_owner(&self) -> bool {
        self.is_active() && self.role == Role::Owner
    }

    pub(crate) fn change_access(&mut self, role: Role, permissions: Vec<Permission>) {
        self.role = role;
        self.permissions = normalize(role, permissions);
    }

    pub(crate) fn remove(&mut self, at: DateTime<Utc>) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(at);
        }
    }
}

fn normalize(role: Role, permissions: Vec<Permission>) -> Vec<Permission> {
    match role {
        Role::Owner => Vec::new(),
        Role::Restricted => permissions
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &[&str] = &["partner:read", "partner:create"];

    fn permission(value: &str) -> Permission {
        Permission::new(value, CATALOG).unwrap()
    }

    #[test]
    fn owner_keeps_no_permissions() {
        let member = Member::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Role::Owner,
            vec![permission("partner:read")],
        );

        assert!(member.permissions().is_empty());
    }

    #[test]
    fn restricted_permissions_are_sorted_without_duplicates() {
        let member = Member::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Role::Restricted,
            vec![
                permission("partner:read"),
                permission("partner:create"),
                permission("partner:read"),
            ],
        );

        assert_eq!(
            member.permissions(),
            &[permission("partner:create"), permission("partner:read")]
        );
    }

    #[test]
    fn promoting_to_owner_clears_permissions() {
        let mut member = Member::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Role::Restricted,
            vec![permission("partner:read")],
        );

        member.change_access(Role::Owner, vec![permission("partner:read")]);

        assert_eq!(member.role(), Role::Owner);
        assert!(member.permissions().is_empty());
    }

    #[test]
    fn removed_owner_is_not_an_active_owner() {
        let mut member = Member::new(Uuid::now_v7(), Uuid::now_v7(), Role::Owner, Vec::new());

        member.remove(Utc::now());

        assert!(!member.is_active_owner());
    }
}
