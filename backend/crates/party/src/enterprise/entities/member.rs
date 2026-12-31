use std::collections::BTreeSet;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::DomainError;
use shared_kernel::value_objects::Permission;
use uuid::Uuid;

use crate::enterprise::value_objects::member::role::Role;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    id: Uuid,
    company_id: Uuid,
    user_id: Uuid,
    role: Role,
    permissions: BTreeSet<Permission>,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
}

pub struct MemberRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub user_id: Uuid,
    pub role: Role,
    pub permissions: BTreeSet<Permission>,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Member {
    pub(super) fn new(
        company_id: Uuid,
        user_id: Uuid,
        role: Role,
        permissions: BTreeSet<Permission>,
    ) -> Result<Self, DomainError> {
        check_access(role, &permissions)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id,
            user_id,
            role,
            permissions,
            created_at: shared_kernel::now(),
            deleted_at: None,
        })
    }

    pub fn restore(record: MemberRecord) -> Result<Self, DomainError> {
        check_access(record.role, &record.permissions)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            user_id: record.user_id,
            role: record.role,
            permissions: record.permissions,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn permissions(&self) -> &BTreeSet<Permission> {
        &self.permissions
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    /// The day the membership began, in Brasília.
    pub fn joined_on(&self) -> NaiveDate {
        joined_on(self.created_at)
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn is_owner(&self) -> bool {
        self.role == Role::Owner
    }

    pub fn is_active(&self) -> bool {
        self.deleted_at.is_none()
    }

    pub(super) fn change_access(
        &mut self,
        role: Role,
        permissions: BTreeSet<Permission>,
    ) -> Result<(), DomainError> {
        check_access(role, &permissions)?;
        self.role = role;
        self.permissions = permissions;
        Ok(())
    }

    pub(super) fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }
}

/// The Brasília day of a membership's `created_at`: the one a termination is compared with.
pub fn joined_on(created_at: DateTime<Utc>) -> NaiveDate {
    created_at.with_timezone(&Sao_Paulo).date_naive()
}

fn check_access(role: Role, permissions: &BTreeSet<Permission>) -> Result<(), DomainError> {
    if role == Role::Owner && !permissions.is_empty() {
        return Err(DomainError::Invalid {
            field: "permissions",
            message: "Um dono já tem todas as permissões: não informe permissões.".to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn permissions(values: &[&str]) -> BTreeSet<Permission> {
        values
            .iter()
            .map(|value| Permission::new(value, values).unwrap())
            .collect()
    }

    #[test]
    fn a_restricted_member_keeps_its_permissions() {
        let member = Member::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Role::Restricted,
            permissions(&["partner:read"]),
        )
        .unwrap();

        assert!(!member.is_owner());
        assert!(member.is_active());
        assert_eq!(member.permissions(), &permissions(&["partner:read"]));
    }

    #[test]
    fn an_owner_cannot_carry_permissions() {
        assert!(matches!(
            Member::new(
                Uuid::now_v7(),
                Uuid::now_v7(),
                Role::Owner,
                permissions(&["partner:read"])
            ),
            Err(DomainError::Invalid {
                field: "permissions",
                ..
            })
        ));
    }

    #[test]
    fn restore_rejects_an_owner_with_permissions() {
        assert!(
            Member::restore(MemberRecord {
                id: Uuid::now_v7(),
                company_id: Uuid::now_v7(),
                user_id: Uuid::now_v7(),
                role: Role::Owner,
                permissions: permissions(&["partner:read"]),
                created_at: Utc::now(),
                deleted_at: None,
            })
            .is_err()
        );
    }

    #[test]
    fn change_access_to_owner_with_permissions_is_rejected_and_changes_nothing() {
        let mut member = Member::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Role::Restricted,
            permissions(&["partner:read"]),
        )
        .unwrap();

        assert!(
            member
                .change_access(Role::Owner, permissions(&["partner:read"]))
                .is_err()
        );
        assert_eq!(member.role(), Role::Restricted);
    }

    fn restricted(values: &[&str]) -> Member {
        Member::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Role::Restricted,
            permissions(values),
        )
        .unwrap()
    }

    #[test]
    fn the_day_a_member_joined_is_brasilias() {
        for (created_at, day) in [
            ("2026-10-01T02:59:59Z", "2026-09-30"),
            ("2026-10-01T03:00:00Z", "2026-10-01"),
        ] {
            assert_eq!(
                joined_on(created_at.parse().unwrap()),
                day.parse::<NaiveDate>().unwrap()
            );
        }
    }

    #[test]
    fn a_restricted_member_can_have_no_permissions() {
        let member = restricted(&[]);

        assert!(member.permissions().is_empty());
        assert!(!member.is_owner());
    }

    #[test]
    fn an_owner_without_permissions_is_valid() {
        let member =
            Member::new(Uuid::now_v7(), Uuid::now_v7(), Role::Owner, BTreeSet::new()).unwrap();

        assert!(member.is_owner());
    }

    #[test]
    fn remove_makes_the_member_inactive_and_sets_deleted_at_once() {
        let mut member = restricted(&["partner:read"]);

        member.remove();
        let removed_at = member.deleted_at();
        member.remove();

        assert!(!member.is_active());
        assert!(removed_at.is_some());
        assert_eq!(member.deleted_at(), removed_at);
    }

    #[test]
    fn change_access_replaces_the_role_and_the_permissions() {
        let mut member = restricted(&["partner:read"]);

        member.change_access(Role::Owner, BTreeSet::new()).unwrap();

        assert!(member.is_owner());
        assert!(member.permissions().is_empty());
    }

    #[test]
    fn restore_keeps_the_stored_values() {
        let member = restricted(&["partner:read"]);

        let restored = Member::restore(MemberRecord {
            id: member.id(),
            company_id: member.company_id(),
            user_id: member.user_id(),
            role: member.role(),
            permissions: member.permissions().clone(),
            created_at: member.created_at(),
            deleted_at: None,
        })
        .unwrap();

        assert_eq!(restored, member);
    }
}
