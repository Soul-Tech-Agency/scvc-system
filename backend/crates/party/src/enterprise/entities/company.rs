use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{CompanyKind, Document, Permission};
use uuid::Uuid;

use super::{Member, required_name};
use crate::enterprise::value_objects::Role;

pub(crate) const LAST_OWNER_MESSAGE: &str = "A empresa precisa ter pelo menos um dono.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Company {
    id: Uuid,
    name: String,
    document: Document,
    kind: CompanyKind,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    members: Vec<Member>,
}

impl Company {
    pub(crate) fn new(
        name: &str,
        document: Document,
        kind: CompanyKind,
        owner_user_id: Uuid,
    ) -> Result<Self, DomainError> {
        let id = Uuid::now_v7();
        Ok(Self {
            id,
            name: company_name(name)?,
            document,
            kind,
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
            members: vec![Member::new(id, owner_user_id, Role::Owner, Vec::new())],
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(
        id: Uuid,
        name: String,
        document: Document,
        kind: CompanyKind,
        version: i64,
        created_at: DateTime<Utc>,
        deleted_at: Option<DateTime<Utc>>,
        members: Vec<Member>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id,
            name: required_name(&name)?,
            document,
            kind,
            version,
            created_at,
            deleted_at,
            members,
        })
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn document(&self) -> &Document {
        &self.document
    }

    pub(crate) fn kind(&self) -> CompanyKind {
        self.kind
    }

    pub(crate) fn version(&self) -> i64 {
        self.version
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    pub(crate) fn members(&self) -> &[Member] {
        &self.members
    }

    pub(crate) fn member(&self, member_id: Uuid) -> Option<&Member> {
        self.members.iter().find(|member| member.id() == member_id)
    }

    pub(crate) fn active_member(&self, member_id: Uuid) -> Option<&Member> {
        self.member(member_id).filter(|member| member.is_active())
    }

    pub(crate) fn is_owner(&self, user_id: Uuid) -> bool {
        self.members
            .iter()
            .any(|member| member.user_id() == user_id && member.is_active_owner())
    }

    pub(crate) fn is_sole_owner(&self, user_id: Uuid) -> bool {
        self.is_owner(user_id)
            && self
                .members
                .iter()
                .filter(|member| member.is_active_owner())
                .all(|member| member.user_id() == user_id)
    }

    pub(crate) fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = company_name(name)?;
        Ok(())
    }

    pub(crate) fn remove(&mut self, at: DateTime<Utc>) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(at);
        }
    }

    pub(crate) fn change_member_access(
        &mut self,
        member_id: Uuid,
        role: Role,
        permissions: Vec<Permission>,
    ) -> Result<(), DomainError> {
        let mut members = self.members.clone();
        member_mut(&mut members, member_id)?.change_access(role, permissions);
        self.replace_members(members)
    }

    pub(crate) fn remove_member(
        &mut self,
        member_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let mut members = self.members.clone();
        member_mut(&mut members, member_id)?.remove(at);
        self.replace_members(members)
    }

    pub(crate) fn purge_member(&mut self, member_id: Uuid) -> Result<Member, DomainError> {
        let mut members = self.members.clone();
        let position = members
            .iter()
            .position(|member| member.id() == member_id)
            .ok_or_else(member_not_found)?;
        let purged = members.remove(position);
        self.replace_members(members)?;
        Ok(purged)
    }

    pub(crate) fn remove_user(
        &mut self,
        user_id: Uuid,
        at: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, DomainError> {
        let mut members = self.members.clone();
        let mut removed = Vec::new();
        for member in members
            .iter_mut()
            .filter(|member| member.user_id() == user_id && member.is_active())
        {
            member.remove(at);
            removed.push(member.id());
        }
        self.replace_members(members)?;
        Ok(removed)
    }

    pub(crate) fn purge_user(&mut self, user_id: Uuid) -> Result<Vec<Uuid>, DomainError> {
        let (purged, kept): (Vec<Member>, Vec<Member>) = self
            .members
            .clone()
            .into_iter()
            .partition(|member| member.user_id() == user_id);
        self.replace_members(kept)?;
        Ok(purged.iter().map(Member::id).collect())
    }

    fn replace_members(&mut self, members: Vec<Member>) -> Result<(), DomainError> {
        if !members.iter().any(Member::is_active_owner) {
            return Err(DomainError::rule("last_owner", LAST_OWNER_MESSAGE));
        }
        self.members = members;
        Ok(())
    }
}

fn company_name(value: &str) -> Result<String, DomainError> {
    if value.chars().any(char::is_control) {
        return Err(DomainError::invalid("name", "Informe o nome."));
    }
    required_name(value)
}

fn member_mut(members: &mut [Member], member_id: Uuid) -> Result<&mut Member, DomainError> {
    members
        .iter_mut()
        .find(|member| member.id() == member_id)
        .ok_or_else(member_not_found)
}

fn member_not_found() -> DomainError {
    DomainError::invalid("member_id", "Membro não encontrado.")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn company(owner_user_id: Uuid) -> Company {
        Company::new(
            "Fazenda Boa Vista",
            Document::new("11222333000181").unwrap(),
            CompanyKind::Farm,
            owner_user_id,
        )
        .unwrap()
    }

    pub(crate) fn with_member(company: Company, user_id: Uuid, role: Role) -> Company {
        let mut members = company.members().to_vec();
        members.push(Member::new(company.id(), user_id, role, Vec::new()));
        Company::restore(
            company.id(),
            company.name().to_string(),
            company.document().clone(),
            company.kind(),
            company.version(),
            company.created_at(),
            company.deleted_at(),
            members,
        )
        .unwrap()
    }

    fn member_of(company: &Company, user_id: Uuid) -> Uuid {
        company
            .members()
            .iter()
            .find(|member| member.user_id() == user_id)
            .map(Member::id)
            .unwrap()
    }

    fn is_last_owner(result: Result<impl std::fmt::Debug, DomainError>) -> bool {
        matches!(
            result,
            Err(DomainError::Rule {
                code: "last_owner",
                ..
            })
        )
    }

    #[test]
    fn new_company_has_its_creator_as_owner() {
        let user_id = Uuid::now_v7();
        let company = company(user_id);

        assert_eq!(company.members().len(), 1);
        assert!(company.is_owner(user_id));
        assert_eq!(company.members()[0].company_id(), company.id());
        assert_eq!(company.version(), 0);
    }

    #[test]
    fn rejects_an_empty_name() {
        let result = Company::new(
            " ",
            Document::new("11222333000181").unwrap(),
            CompanyKind::GrainMerchant,
            Uuid::now_v7(),
        );

        assert!(matches!(
            result,
            Err(DomainError::Invalid { field: "name", .. })
        ));
    }

    #[test]
    fn rejects_control_characters_in_the_name() {
        for name in ["Fazenda\r\nBoa Vista", "Fazenda\nBoa Vista", "Fazenda\u{0}"] {
            let result = Company::new(
                name,
                Document::new("11222333000181").unwrap(),
                CompanyKind::GrainMerchant,
                Uuid::now_v7(),
            );

            assert!(matches!(
                result,
                Err(DomainError::Invalid { field: "name", .. })
            ));
        }
        let mut company = company(Uuid::now_v7());
        let before = company.name().to_string();

        assert!(matches!(
            company.rename("Outro\rnome"),
            Err(DomainError::Invalid { field: "name", .. })
        ));
        assert_eq!(company.name(), before);
    }

    #[test]
    fn demoting_the_last_owner_is_rejected() {
        let owner = Uuid::now_v7();
        let mut company = company(owner);
        let member_id = member_of(&company, owner);

        let result = company.change_member_access(member_id, Role::Restricted, Vec::new());

        assert!(is_last_owner(result));
        assert!(company.is_owner(owner));
    }

    #[test]
    fn demoting_an_owner_works_when_another_owner_remains() {
        let owner = Uuid::now_v7();
        let other = Uuid::now_v7();
        let mut company = with_member(company(owner), other, Role::Owner);
        let member_id = member_of(&company, owner);

        company
            .change_member_access(member_id, Role::Restricted, Vec::new())
            .unwrap();

        assert!(!company.is_owner(owner));
        assert!(company.is_owner(other));
    }

    #[test]
    fn removing_the_last_owner_is_rejected() {
        let owner = Uuid::now_v7();
        let mut company = company(owner);
        let member_id = member_of(&company, owner);

        assert!(is_last_owner(company.remove_member(member_id, Utc::now())));
        assert!(company.active_member(member_id).is_some());
    }

    #[test]
    fn removing_a_restricted_member_keeps_it_as_removed() {
        let owner = Uuid::now_v7();
        let other = Uuid::now_v7();
        let mut company = with_member(company(owner), other, Role::Restricted);
        let member_id = member_of(&company, other);

        company.remove_member(member_id, Utc::now()).unwrap();

        assert!(company.active_member(member_id).is_none());
        assert!(company.member(member_id).is_some());
    }

    #[test]
    fn purging_the_last_owner_is_rejected() {
        let owner = Uuid::now_v7();
        let mut company = company(owner);
        let member_id = member_of(&company, owner);

        assert!(is_last_owner(company.purge_member(member_id)));
        assert_eq!(company.members().len(), 1);
    }

    #[test]
    fn purging_a_member_drops_it() {
        let owner = Uuid::now_v7();
        let other = Uuid::now_v7();
        let mut company = with_member(company(owner), other, Role::Restricted);
        let member_id = member_of(&company, other);

        let purged = company.purge_member(member_id).unwrap();

        assert_eq!(purged.user_id(), other);
        assert!(company.member(member_id).is_none());
    }

    #[test]
    fn a_removed_owner_does_not_count_as_owner() {
        let owner = Uuid::now_v7();
        let other = Uuid::now_v7();
        let mut company = with_member(company(owner), other, Role::Owner);
        let other_member = member_of(&company, other);
        company.remove_member(other_member, Utc::now()).unwrap();

        assert!(company.is_sole_owner(owner));
        let owner_member = member_of(&company, owner);
        assert!(is_last_owner(
            company.remove_member(owner_member, Utc::now())
        ));
    }

    #[test]
    fn sole_owner_is_false_with_another_owner() {
        let owner = Uuid::now_v7();
        let other = Uuid::now_v7();
        let company = with_member(company(owner), other, Role::Owner);

        assert!(!company.is_sole_owner(owner));
    }

    #[test]
    fn sole_owner_is_false_for_a_restricted_member() {
        let owner = Uuid::now_v7();
        let other = Uuid::now_v7();
        let company = with_member(company(owner), other, Role::Restricted);

        assert!(!company.is_sole_owner(other));
    }

    #[test]
    fn remove_user_removes_its_active_memberships() {
        let owner = Uuid::now_v7();
        let other = Uuid::now_v7();
        let mut company = with_member(company(owner), other, Role::Restricted);

        let removed = company.remove_user(other, Utc::now()).unwrap();

        assert_eq!(removed, vec![member_of(&company, other)]);
        assert!(company.active_member(removed[0]).is_none());
    }

    #[test]
    fn remove_user_rejects_the_sole_owner() {
        let owner = Uuid::now_v7();
        let mut company = company(owner);

        assert!(is_last_owner(company.remove_user(owner, Utc::now())));
    }

    #[test]
    fn purge_user_drops_removed_memberships_too() {
        let owner = Uuid::now_v7();
        let other = Uuid::now_v7();
        let mut company = with_member(company(owner), other, Role::Restricted);
        company.remove_user(other, Utc::now()).unwrap();

        let purged = company.purge_user(other).unwrap();

        assert_eq!(purged.len(), 1);
        assert_eq!(company.members().len(), 1);
    }

    #[test]
    fn remove_sets_deleted_at() {
        let mut company = company(Uuid::now_v7());
        let at = Utc::now();

        company.remove(at);

        assert_eq!(company.deleted_at(), Some(at));
    }
}
