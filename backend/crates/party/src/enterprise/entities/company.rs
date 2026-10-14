use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{CompanyKind, Document, Permission};
use uuid::Uuid;

use super::member::Member;
use super::required_name;
use crate::enterprise::value_objects::member::role::Role;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Company {
    id: Uuid,
    name: String,
    document: Document,
    kind: CompanyKind,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    members: Vec<Member>,
}

pub struct CompanyRecord {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub kind: CompanyKind,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub members: Vec<Member>,
}

impl Company {
    pub fn new(
        name: &str,
        document: Document,
        kind: CompanyKind,
        owner_user_id: Uuid,
    ) -> Result<Self, DomainError> {
        let id = Uuid::now_v7();
        let owner = Member::new(id, owner_user_id, Role::Owner, BTreeSet::new())?;

        Ok(Self {
            id,
            name: required_name(name)?,
            document,
            kind,
            version: 1,
            created_at: Utc::now(),
            deleted_at: None,
            members: vec![owner],
        })
    }

    pub fn restore(record: CompanyRecord) -> Result<Self, DomainError> {
        if record
            .members
            .iter()
            .any(|member| member.company_id() != record.id)
        {
            return Err(DomainError::Invalid {
                field: "members",
                message: "Membro de outra companhia.".to_string(),
            });
        }

        let company = Self {
            id: record.id,
            name: required_name(&record.name)?,
            document: record.document,
            kind: record.kind,
            version: record.version,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            members: record.members,
        };
        company.ensure_an_owner_remains(None)?;
        Ok(company)
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn kind(&self) -> CompanyKind {
        self.kind
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub fn members(&self) -> &[Member] {
        &self.members
    }

    pub fn member(&self, member_id: Uuid) -> Option<&Member> {
        self.members.iter().find(|member| member.id() == member_id)
    }

    pub fn active_member(&self, member_id: Uuid) -> Option<&Member> {
        self.member(member_id).filter(|member| member.is_active())
    }

    pub fn active_member_of(&self, user_id: Uuid) -> Option<&Member> {
        self.members
            .iter()
            .find(|member| member.is_active() && member.user_id() == user_id)
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = required_name(name)?;
        Ok(())
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }

    pub fn add_member(
        &mut self,
        user_id: Uuid,
        role: Role,
        permissions: BTreeSet<Permission>,
    ) -> Result<&Member, DomainError> {
        if self.active_member_of(user_id).is_some() {
            return Err(DomainError::Rule {
                code: "member_already_exists",
                message: "Esta pessoa já é membro da companhia.".to_string(),
            });
        }

        let member = Member::new(self.id, user_id, role, permissions)?;
        self.members.push(member);
        Ok(&self.members[self.members.len() - 1])
    }

    pub fn change_member_access(
        &mut self,
        member_id: Uuid,
        role: Role,
        permissions: BTreeSet<Permission>,
    ) -> Result<&Member, DomainError> {
        let index = self.active_index(member_id)?;
        if self.members[index].is_owner() && role != Role::Owner {
            self.ensure_an_owner_remains(Some(member_id))?;
        }

        self.members[index].change_access(role, permissions)?;
        Ok(&self.members[index])
    }

    pub fn remove_member(&mut self, member_id: Uuid) -> Result<&Member, DomainError> {
        let index = self.active_index(member_id)?;
        if self.members[index].is_owner() {
            self.ensure_an_owner_remains(Some(member_id))?;
        }

        self.members[index].remove();
        Ok(&self.members[index])
    }

    pub fn purge_member(&mut self, member_id: Uuid) -> Result<Member, DomainError> {
        let index = self
            .members
            .iter()
            .position(|member| member.id() == member_id)
            .ok_or_else(member_not_found)?;
        let member = &self.members[index];
        if member.is_active() && member.is_owner() {
            self.ensure_an_owner_remains(Some(member_id))?;
        }

        Ok(self.members.remove(index))
    }

    pub fn remove_member_of(&mut self, user_id: Uuid) -> Result<Option<&Member>, DomainError> {
        match self.active_member_of(user_id).map(Member::id) {
            Some(member_id) => self.remove_member(member_id).map(Some),
            None => Ok(None),
        }
    }

    pub fn purge_members_of(&mut self, user_id: Uuid) -> Result<Vec<Member>, DomainError> {
        if let Some(member) = self.active_member_of(user_id)
            && member.is_owner()
        {
            self.ensure_an_owner_remains(Some(member.id()))?;
        }

        let (purged, kept) = std::mem::take(&mut self.members)
            .into_iter()
            .partition(|member| member.user_id() == user_id);
        self.members = kept;
        Ok(purged)
    }

    fn active_index(&self, member_id: Uuid) -> Result<usize, DomainError> {
        self.members
            .iter()
            .position(|member| member.id() == member_id && member.is_active())
            .ok_or_else(member_not_found)
    }

    fn ensure_an_owner_remains(&self, without: Option<Uuid>) -> Result<(), DomainError> {
        let has_owner = self
            .members
            .iter()
            .any(|member| member.is_active() && member.is_owner() && Some(member.id()) != without);

        if has_owner {
            Ok(())
        } else {
            Err(DomainError::Rule {
                code: "last_owner",
                message: "A companhia precisa ter pelo menos um dono.".to_string(),
            })
        }
    }
}

fn member_not_found() -> DomainError {
    DomainError::Rule {
        code: "member_not_found",
        message: "Membro não encontrado.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &[&str] = &["partner:read", "partner:create"];

    fn permissions(values: &[&str]) -> BTreeSet<Permission> {
        values
            .iter()
            .map(|value| Permission::new(value, CATALOG).unwrap())
            .collect()
    }

    fn company(owner_user_id: Uuid) -> Company {
        Company::new(
            "Cerealista Boa Safra",
            Document::new("11222333000181").unwrap(),
            CompanyKind::GrainMerchant,
            owner_user_id,
        )
        .unwrap()
    }

    #[test]
    fn a_new_company_has_its_creator_as_the_only_owner() {
        let user_id = Uuid::now_v7();
        let company = company(user_id);

        assert_eq!(company.members().len(), 1);
        let owner = company.active_member_of(user_id).unwrap();
        assert!(owner.is_owner());
        assert!(owner.permissions().is_empty());
        assert_eq!(owner.company_id(), company.id());
    }

    #[test]
    fn rejects_an_empty_name() {
        assert!(matches!(
            Company::new(
                " ",
                Document::new("11222333000181").unwrap(),
                CompanyKind::Farm,
                Uuid::now_v7()
            ),
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn add_member_rejects_a_user_already_member() {
        let user_id = Uuid::now_v7();
        let mut company = company(user_id);

        assert!(matches!(
            company.add_member(user_id, Role::Restricted, BTreeSet::new()),
            Err(DomainError::Rule {
                code: "member_already_exists",
                ..
            })
        ));
    }

    #[test]
    fn a_removed_member_can_be_added_again() {
        let mut company = company(Uuid::now_v7());
        let user_id = Uuid::now_v7();
        let member_id = company
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(member_id).unwrap();

        assert!(
            company
                .add_member(user_id, Role::Restricted, BTreeSet::new())
                .is_ok()
        );
        assert_eq!(company.members().len(), 3);
    }

    #[test]
    fn the_last_owner_cannot_be_removed() {
        let user_id = Uuid::now_v7();
        let mut company = company(user_id);
        let owner_id = company.active_member_of(user_id).unwrap().id();

        assert!(matches!(
            company.remove_member(owner_id),
            Err(DomainError::Rule {
                code: "last_owner",
                ..
            })
        ));
        assert!(company.active_member(owner_id).is_some());
    }

    #[test]
    fn the_last_owner_cannot_be_demoted() {
        let user_id = Uuid::now_v7();
        let mut company = company(user_id);
        let owner_id = company.active_member_of(user_id).unwrap().id();

        assert!(matches!(
            company.change_member_access(owner_id, Role::Restricted, BTreeSet::new()),
            Err(DomainError::Rule {
                code: "last_owner",
                ..
            })
        ));
        assert!(company.member(owner_id).unwrap().is_owner());
    }

    #[test]
    fn an_owner_can_be_removed_when_another_owner_remains() {
        let user_id = Uuid::now_v7();
        let mut company = company(user_id);
        let owner_id = company.active_member_of(user_id).unwrap().id();
        company
            .add_member(Uuid::now_v7(), Role::Owner, BTreeSet::new())
            .unwrap();

        let removed = company.remove_member(owner_id).unwrap();

        assert!(!removed.is_active());
    }

    #[test]
    fn the_last_owner_cannot_be_purged() {
        let user_id = Uuid::now_v7();
        let mut company = company(user_id);
        let owner_id = company.active_member_of(user_id).unwrap().id();

        assert!(company.purge_member(owner_id).is_err());
        assert_eq!(company.members().len(), 1);
    }

    #[test]
    fn a_removed_member_can_be_purged() {
        let mut company = company(Uuid::now_v7());
        let member_id = company
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(member_id).unwrap();

        let purged = company.purge_member(member_id).unwrap();

        assert_eq!(purged.id(), member_id);
        assert!(company.member(member_id).is_none());
    }

    #[test]
    fn change_member_access_replaces_role_and_permissions() {
        let mut company = company(Uuid::now_v7());
        let member_id = company
            .add_member(
                Uuid::now_v7(),
                Role::Restricted,
                permissions(&["partner:read"]),
            )
            .unwrap()
            .id();

        let member = company
            .change_member_access(
                member_id,
                Role::Restricted,
                permissions(&["partner:create"]),
            )
            .unwrap();

        assert_eq!(member.permissions(), &permissions(&["partner:create"]));
    }

    #[test]
    fn a_removed_member_cannot_be_changed() {
        let mut company = company(Uuid::now_v7());
        let member_id = company
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(member_id).unwrap();

        assert!(matches!(
            company.change_member_access(member_id, Role::Restricted, BTreeSet::new()),
            Err(DomainError::Rule {
                code: "member_not_found",
                ..
            })
        ));
    }

    #[test]
    fn remove_member_of_a_user_without_membership_changes_nothing() {
        let mut company = company(Uuid::now_v7());

        assert!(company.remove_member_of(Uuid::now_v7()).unwrap().is_none());
    }

    #[test]
    fn purge_members_of_drops_every_row_of_the_user() {
        let mut company = company(Uuid::now_v7());
        let user_id = Uuid::now_v7();
        let first = company
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(first).unwrap();
        company
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap();

        let purged = company.purge_members_of(user_id).unwrap();

        assert_eq!(purged.len(), 2);
        assert_eq!(company.members().len(), 1);
    }

    #[test]
    fn purge_members_of_the_only_owner_is_rejected() {
        let user_id = Uuid::now_v7();
        let mut company = company(user_id);

        assert!(matches!(
            company.purge_members_of(user_id),
            Err(DomainError::Rule {
                code: "last_owner",
                ..
            })
        ));
        assert_eq!(company.members().len(), 1);
    }

    #[test]
    fn restore_rejects_a_company_without_an_active_owner() {
        let company = company(Uuid::now_v7());
        let member = Member::restore(crate::enterprise::entities::member::MemberRecord {
            id: Uuid::now_v7(),
            company_id: company.id(),
            user_id: Uuid::now_v7(),
            role: Role::Restricted,
            permissions: BTreeSet::new(),
            created_at: Utc::now(),
            deleted_at: None,
        })
        .unwrap();

        assert!(
            Company::restore(CompanyRecord {
                id: company.id(),
                name: company.name().to_string(),
                document: company.document().clone(),
                kind: company.kind(),
                version: company.version(),
                created_at: company.created_at(),
                deleted_at: None,
                members: vec![member],
            })
            .is_err()
        );
    }

    #[test]
    fn restore_rejects_a_member_of_another_company() {
        let other = company(Uuid::now_v7());
        let company = company(Uuid::now_v7());

        assert!(
            Company::restore(CompanyRecord {
                id: company.id(),
                name: company.name().to_string(),
                document: company.document().clone(),
                kind: company.kind(),
                version: company.version(),
                created_at: company.created_at(),
                deleted_at: None,
                members: other.members().to_vec(),
            })
            .is_err()
        );
    }

    #[test]
    fn a_new_company_starts_at_version_one_and_not_removed() {
        let company = company(Uuid::now_v7());

        assert_eq!(company.version(), 1);
        assert_eq!(company.deleted_at(), None);
        assert_eq!(company.kind(), CompanyKind::GrainMerchant);
    }

    #[test]
    fn trims_the_name() {
        let renamed = {
            let mut company = company(Uuid::now_v7());
            company.rename("  Nova Safra  ").unwrap();
            company
        };

        assert_eq!(renamed.name(), "Nova Safra");
    }

    #[test]
    fn rename_rejects_an_empty_name_and_keeps_the_old_one() {
        let mut company = company(Uuid::now_v7());

        assert!(matches!(
            company.rename("  "),
            Err(DomainError::Invalid { field: "name", .. })
        ));
        assert_eq!(company.name(), "Cerealista Boa Safra");
    }

    #[test]
    fn remove_sets_deleted_at_once_and_keeps_the_members() {
        let mut company = company(Uuid::now_v7());

        company.remove();
        let removed_at = company.deleted_at();
        company.remove();

        assert!(removed_at.is_some());
        assert_eq!(company.deleted_at(), removed_at);
        assert_eq!(company.members().len(), 1);
    }

    #[test]
    fn an_owner_cannot_be_added_with_permissions() {
        let mut company = company(Uuid::now_v7());

        assert!(matches!(
            company.add_member(Uuid::now_v7(), Role::Owner, permissions(&["partner:read"])),
            Err(DomainError::Invalid {
                field: "permissions",
                ..
            })
        ));
        assert_eq!(company.members().len(), 1);
    }

    #[test]
    fn a_removed_owner_does_not_count_as_the_remaining_owner() {
        let user_id = Uuid::now_v7();
        let mut company = company(user_id);
        let first = company.active_member_of(user_id).unwrap().id();
        let second = company
            .add_member(Uuid::now_v7(), Role::Owner, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(first).unwrap();

        assert!(matches!(
            company.remove_member(second),
            Err(DomainError::Rule {
                code: "last_owner",
                ..
            })
        ));
        assert!(matches!(
            company.change_member_access(second, Role::Restricted, BTreeSet::new()),
            Err(DomainError::Rule {
                code: "last_owner",
                ..
            })
        ));
    }

    #[test]
    fn a_restricted_member_is_promoted_to_owner_and_loses_the_permission_list() {
        let mut company = company(Uuid::now_v7());
        let member_id = company
            .add_member(
                Uuid::now_v7(),
                Role::Restricted,
                permissions(&["partner:read"]),
            )
            .unwrap()
            .id();

        let member = company
            .change_member_access(member_id, Role::Owner, BTreeSet::new())
            .unwrap();

        assert!(member.is_owner());
        assert!(member.permissions().is_empty());
    }

    #[test]
    fn a_failed_change_leaves_the_member_as_it_was() {
        let mut company = company(Uuid::now_v7());
        let member_id = company
            .add_member(
                Uuid::now_v7(),
                Role::Restricted,
                permissions(&["partner:read"]),
            )
            .unwrap()
            .id();

        assert!(
            company
                .change_member_access(member_id, Role::Owner, permissions(&["partner:read"]))
                .is_err()
        );

        let member = company.member(member_id).unwrap();
        assert_eq!(member.role(), Role::Restricted);
        assert_eq!(member.permissions(), &permissions(&["partner:read"]));
    }

    #[test]
    fn remove_member_of_marks_only_the_active_membership() {
        let mut company = company(Uuid::now_v7());
        let user_id = Uuid::now_v7();
        company
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap();

        let removed = company.remove_member_of(user_id).unwrap().unwrap();

        assert!(!removed.is_active());
        assert!(company.active_member_of(user_id).is_none());
        assert!(company.remove_member_of(user_id).unwrap().is_none());
    }

    #[test]
    fn an_unknown_member_is_a_rule_error_everywhere() {
        let mut company = company(Uuid::now_v7());
        let unknown = Uuid::now_v7();

        for result in [
            company.remove_member(unknown).map(|_| ()),
            company.purge_member(unknown).map(|_| ()),
            company
                .change_member_access(unknown, Role::Restricted, BTreeSet::new())
                .map(|_| ()),
        ] {
            assert!(matches!(
                result,
                Err(DomainError::Rule {
                    code: "member_not_found",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_removed_company_still_restores_with_its_owner() {
        let source = company(Uuid::now_v7());

        let restored = Company::restore(CompanyRecord {
            id: source.id(),
            name: source.name().to_string(),
            document: source.document().clone(),
            kind: source.kind(),
            version: 3,
            created_at: source.created_at(),
            deleted_at: Some(Utc::now()),
            members: source.members().to_vec(),
        })
        .unwrap();

        assert_eq!(restored.version(), 3);
        assert!(restored.deleted_at().is_some());
    }

    #[test]
    fn restore_rejects_an_empty_name() {
        let source = company(Uuid::now_v7());

        assert!(
            Company::restore(CompanyRecord {
                id: source.id(),
                name: " ".to_string(),
                document: source.document().clone(),
                kind: source.kind(),
                version: 1,
                created_at: source.created_at(),
                deleted_at: None,
                members: source.members().to_vec(),
            })
            .is_err()
        );
    }
}
