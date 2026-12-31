use std::collections::BTreeSet;

use chrono::{DateTime, TimeDelta, Utc};
use chrono_tz::America::Sao_Paulo;
use shared_kernel::DomainError;
use shared_kernel::value_objects::{Channel, CompanyKind, Document, Permission};
use uuid::Uuid;

use super::company_purge_request::CompanyPurgeRequest;
use super::member::Member;
use super::required_name;
use crate::enterprise::value_objects::company_purge_request::status::CompanyPurgeStatus;
use crate::enterprise::value_objects::member::role::Role;

/// How many companies a person creates in 24 hours, the removed ones included.
pub const COMPANIES_A_DAY: i64 = 5;
/// How many companies a person has created in all, the removed ones left out.
pub const COMPANIES_IN_ALL: i64 = 30;

const PURGE_DELAY_HOURS: i64 = 24;
/// How long who created a company stays among its members before being purged from it.
const CREATOR_STAYS_HOURS: i64 = 24;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Company {
    id: Uuid,
    name: String,
    document: Document,
    kind: CompanyKind,
    assistant_enabled: bool,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    members: Vec<Member>,
    purge_request: Option<CompanyPurgeRequest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurgeStart {
    Canceled,
    Started { removed_now: bool },
}

pub struct CompanyRecord {
    pub id: Uuid,
    pub name: String,
    pub document: Document,
    pub kind: CompanyKind,
    pub assistant_enabled: bool,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub members: Vec<Member>,
    pub purge_request: Option<CompanyPurgeRequest>,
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
            assistant_enabled: false,
            version: 1,
            created_at: shared_kernel::now(),
            deleted_at: None,
            members: vec![owner],
            purge_request: None,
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
        if record
            .purge_request
            .as_ref()
            .is_some_and(|request| request.company_id() != record.id)
        {
            return Err(DomainError::Invalid {
                field: "purge_request",
                message: "Pedido de outra companhia.".to_string(),
            });
        }

        let company = Self {
            id: record.id,
            name: required_name(&record.name)?,
            document: record.document,
            kind: record.kind,
            assistant_enabled: record.assistant_enabled,
            version: record.version,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            members: record.members,
            purge_request: record.purge_request,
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

    pub fn assistant_enabled(&self) -> bool {
        self.assistant_enabled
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

    pub fn membership_ended_after(&self, user_id: Uuid, at: DateTime<Utc>) -> bool {
        self.members
            .iter()
            .filter(|member| member.user_id() == user_id)
            .any(|member| member.deleted_at().is_some_and(|ended_at| ended_at > at))
    }

    pub fn purge_request(&self) -> Option<&CompanyPurgeRequest> {
        self.purge_request.as_ref()
    }

    pub fn owner_ids(&self) -> Vec<Uuid> {
        self.members
            .iter()
            .filter(|member| member.is_active() && member.is_owner())
            .map(Member::user_id)
            .collect()
    }

    pub fn is_exporting(&self) -> bool {
        self.purge_request
            .as_ref()
            .is_some_and(|request| request.status() == CompanyPurgeStatus::Exporting)
    }

    pub fn request_purge(
        &mut self,
        user_id: Uuid,
        channel: Channel,
    ) -> Result<&CompanyPurgeRequest, DomainError> {
        if self
            .purge_request
            .as_ref()
            .is_some_and(CompanyPurgeRequest::blocks_a_new_request)
        {
            return Err(DomainError::Rule {
                code: "purge_already_scheduled",
                message: "Já existe um pedido para apagar esta companhia.".to_string(),
            });
        }

        let request = CompanyPurgeRequest::new(self.id, user_id, channel, self.owner_ids())?;
        Ok(self.purge_request.insert(request))
    }

    pub fn confirm_purge(
        &mut self,
        purge_request_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> Option<&CompanyPurgeRequest> {
        if !self.is_active_owner(user_id) {
            return None;
        }
        let request = self.purge_request.as_mut().filter(|request| {
            request.id() == purge_request_id && request.requested_by() == user_id
        })?;
        if !request.schedule(now + TimeDelta::hours(PURGE_DELAY_HOURS)) {
            return None;
        }
        Some(request)
    }

    pub fn cancel_purge(
        &mut self,
        user_id: Uuid,
    ) -> Result<Option<CompanyPurgeStatus>, DomainError> {
        let Some(request) = self.purge_request.as_mut() else {
            return Ok(None);
        };
        if request.status() == CompanyPurgeStatus::Exporting {
            return Err(DomainError::Rule {
                code: "purge_not_cancelable",
                message:
                    "A exportação da companhia já começou e o pedido não pode mais ser cancelado."
                        .to_string(),
            });
        }
        Ok(request.cancel(Some(user_id)))
    }

    pub fn start_purge(&mut self, now: DateTime<Utc>) -> Option<PurgeStart> {
        let requested_by = self
            .purge_request
            .as_ref()
            .filter(|request| request.is_due(now))?
            .requested_by();

        if !self.is_active_owner(requested_by) {
            self.purge_request.as_mut()?.cancel(None)?;
            return Some(PurgeStart::Canceled);
        }

        let removed_now = self.deleted_at.is_none();
        if !self.purge_request.as_mut()?.start() {
            return None;
        }
        self.remove();
        Some(PurgeStart::Started { removed_now })
    }

    pub fn rename(&mut self, name: &str) -> Result<(), DomainError> {
        self.name = required_name(name)?;
        Ok(())
    }

    pub fn set_assistant_enabled(&mut self, enabled: bool) {
        self.assistant_enabled = enabled;
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(shared_kernel::now());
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

    pub fn purge_member(
        &mut self,
        member_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<Member, DomainError> {
        let index = self
            .members
            .iter()
            .position(|member| member.id() == member_id)
            .ok_or_else(member_not_found)?;
        let member = &self.members[index];
        if member.is_active() && member.is_owner() {
            self.ensure_an_owner_remains(Some(member_id))?;
        }
        self.ensure_the_creator_stays(member_id, now)?;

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
        if let Some(request) = self.purge_request.as_mut() {
            request.forget_owner(user_id);
        }
        Ok(purged)
    }

    fn is_active_owner(&self, user_id: Uuid) -> bool {
        self.active_member_of(user_id).is_some_and(Member::is_owner)
    }

    fn active_index(&self, member_id: Uuid) -> Result<usize, DomainError> {
        self.members
            .iter()
            .position(|member| member.id() == member_id && member.is_active())
            .ok_or_else(member_not_found)
    }

    /// Who created the company: the first of its memberships, born with it.
    fn creator(&self) -> Option<&Member> {
        self.members
            .iter()
            .min_by_key(|member| (member.created_at(), member.id()))
            .filter(|first| first.created_at() <= self.created_at)
    }

    fn ensure_the_creator_stays(
        &self,
        member_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        let until = self.created_at + TimeDelta::hours(CREATOR_STAYS_HOURS);
        if now >= until || self.creator().map(Member::id) != Some(member_id) {
            return Ok(());
        }
        let next_whole_minute = (until + TimeDelta::seconds(59)).with_timezone(&Sao_Paulo);
        Err(DomainError::Rule {
            code: "company_too_recent",
            message: format!(
                "Quem criou a companhia só pode ser apagado dela de vez a partir de {}, {CREATOR_STAYS_HOURS} horas depois da criação.",
                next_whole_minute.format("%d/%m/%Y às %H:%M")
            ),
        })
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

        assert!(company.purge_member(owner_id, Utc::now()).is_err());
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

        let purged = company.purge_member(member_id, Utc::now()).unwrap();

        assert_eq!(purged.id(), member_id);
        assert!(!purged.is_active());
        assert!(company.member(member_id).is_none());
    }

    #[test]
    fn an_active_member_is_purged_as_still_active() {
        let mut company = company(Uuid::now_v7());
        let member_id = company
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();

        assert!(
            company
                .purge_member(member_id, Utc::now())
                .unwrap()
                .is_active()
        );
    }

    #[test]
    fn who_created_the_company_is_purged_from_it_only_24_hours_later() {
        let creator = Uuid::now_v7();
        let mut company = company(creator);
        let member_id = company.active_member_of(creator).unwrap().id();
        company
            .add_member(Uuid::now_v7(), Role::Owner, BTreeSet::new())
            .unwrap();
        company.created_at = "2099-12-31T13:15:30Z".parse().unwrap();
        let opens_at = company.created_at + TimeDelta::hours(24);
        let before = opens_at - TimeDelta::seconds(1);

        let as_a_member = company.purge_member(member_id, before);
        company.remove_member(member_id).unwrap();
        let already_removed = company.purge_member(member_id, before);

        for refused in [as_a_member, already_removed] {
            let Err(DomainError::Rule { code, message }) = refused else {
                panic!("expected a refusal");
            };
            assert_eq!(code, "company_too_recent");
            assert_eq!(
                message,
                "Quem criou a companhia só pode ser apagado dela de vez a partir de 01/01/2100 às 10:16, 24 horas depois da criação."
            );
        }
        let purged = company.purge_member(member_id, opens_at).unwrap();
        assert_eq!(purged.user_id(), creator);
    }

    #[test]
    fn erasing_the_account_takes_who_created_the_company_out_of_it_at_any_time() {
        let creator = Uuid::now_v7();
        let mut company = company(creator);
        company
            .add_member(Uuid::now_v7(), Role::Owner, BTreeSet::new())
            .unwrap();

        assert_eq!(company.purge_members_of(creator).unwrap().len(), 1);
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
        assert_eq!(purged.iter().filter(|member| member.is_active()).count(), 1);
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
                assistant_enabled: false,
                version: company.version(),
                created_at: company.created_at(),
                deleted_at: None,
                members: vec![member],
                purge_request: None,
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
                assistant_enabled: false,
                version: company.version(),
                created_at: company.created_at(),
                deleted_at: None,
                members: other.members().to_vec(),
                purge_request: None,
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
    fn a_new_company_has_the_assistant_disabled_until_set() {
        let mut company = company(Uuid::now_v7());
        assert!(!company.assistant_enabled());

        company.set_assistant_enabled(true);
        assert!(company.assistant_enabled());

        company.set_assistant_enabled(false);
        assert!(!company.assistant_enabled());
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
            company.purge_member(unknown, Utc::now()).map(|_| ()),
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
            assistant_enabled: true,
            version: 3,
            created_at: source.created_at(),
            deleted_at: Some(Utc::now()),
            members: source.members().to_vec(),
            purge_request: None,
        })
        .unwrap();

        assert_eq!(restored.version(), 3);
        assert!(restored.assistant_enabled());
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
                assistant_enabled: false,
                version: 1,
                created_at: source.created_at(),
                deleted_at: None,
                members: source.members().to_vec(),
                purge_request: None,
            })
            .is_err()
        );
    }

    fn requested(owner_id: Uuid) -> (Company, Uuid) {
        let mut company = company(owner_id);
        let request_id = company
            .request_purge(owner_id, Channel::Email)
            .unwrap()
            .id();
        (company, request_id)
    }

    fn scheduled(owner_id: Uuid, now: DateTime<Utc>) -> Company {
        let (mut company, request_id) = requested(owner_id);
        company.confirm_purge(request_id, owner_id, now).unwrap();
        company
    }

    #[test]
    fn a_purge_request_awaits_its_code_for_the_owner_who_asked() {
        let owner_id = Uuid::now_v7();
        let (company, request_id) = requested(owner_id);

        let request = company.purge_request().unwrap();
        assert_eq!(request.id(), request_id);
        assert_eq!(request.company_id(), company.id());
        assert_eq!(request.requested_by(), owner_id);
        assert_eq!(request.channel(), Channel::Email);
        assert_eq!(request.status(), CompanyPurgeStatus::AwaitingCode);
        assert!(company.deleted_at().is_none());
    }

    #[test]
    fn a_purge_request_keeps_the_owners_of_the_moment_it_was_asked() {
        let (owner_id, other_owner) = (Uuid::now_v7(), Uuid::now_v7());
        let (former_owner, promoted) = (Uuid::now_v7(), Uuid::now_v7());
        let mut company = company(owner_id);
        for user_id in [other_owner, former_owner] {
            company
                .add_member(user_id, Role::Owner, BTreeSet::new())
                .unwrap();
        }
        company
            .add_member(promoted, Role::Restricted, BTreeSet::new())
            .unwrap();
        company.remove_member_of(former_owner).unwrap();
        company.request_purge(owner_id, Channel::Email).unwrap();

        company.remove_member_of(other_owner).unwrap();
        let member_id = company.active_member_of(promoted).unwrap().id();
        company
            .change_member_access(member_id, Role::Owner, BTreeSet::new())
            .unwrap();

        assert_eq!(
            company.purge_request().unwrap().owner_ids(),
            [owner_id, other_owner]
        );
    }

    #[test]
    fn a_purged_user_leaves_the_owners_of_the_purge_request() {
        let (owner_id, other_owner) = (Uuid::now_v7(), Uuid::now_v7());
        let mut company = company(owner_id);
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        company.request_purge(owner_id, Channel::Email).unwrap();

        company.purge_members_of(other_owner).unwrap();

        assert_eq!(company.purge_request().unwrap().owner_ids(), [owner_id]);
    }

    #[test]
    fn a_new_request_replaces_the_one_awaiting_its_code() {
        let owner_id = Uuid::now_v7();
        let (mut company, first) = requested(owner_id);

        let second = company
            .request_purge(owner_id, Channel::WhatsApp)
            .unwrap()
            .id();

        assert_ne!(first, second);
        assert_eq!(company.purge_request().unwrap().id(), second);
        assert_eq!(
            company.purge_request().unwrap().channel(),
            Channel::WhatsApp
        );
    }

    #[test]
    fn a_scheduled_purge_rejects_another_request() {
        let owner_id = Uuid::now_v7();
        let mut company = scheduled(owner_id, Utc::now());

        match company.request_purge(Uuid::now_v7(), Channel::Email) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "purge_already_scheduled");
                assert_eq!(message, "Já existe um pedido para apagar esta companhia.");
            }
            other => panic!("expected purge_already_scheduled, got {other:?}"),
        }
    }

    #[test]
    fn an_exporting_purge_rejects_another_request() {
        let owner_id = Uuid::now_v7();
        let now = Utc::now();
        let mut company = scheduled(owner_id, now);
        company
            .start_purge(now + TimeDelta::hours(PURGE_DELAY_HOURS))
            .unwrap();

        assert!(matches!(
            company.request_purge(owner_id, Channel::Email),
            Err(DomainError::Rule {
                code: "purge_already_scheduled",
                ..
            })
        ));
    }

    #[test]
    fn confirming_schedules_the_purge_24_hours_later() {
        let owner_id = Uuid::now_v7();
        let (mut company, request_id) = requested(owner_id);
        let now = Utc::now();

        let request = company.confirm_purge(request_id, owner_id, now).unwrap();

        assert_eq!(request.status(), CompanyPurgeStatus::Scheduled);
        assert_eq!(request.purge_at(), Some(now + TimeDelta::hours(24)));
    }

    #[test]
    fn confirming_needs_the_same_request_the_same_user_and_an_owner() {
        let owner_id = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let (mut company, request_id) = requested(owner_id);
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        let now = Utc::now();

        assert!(
            company
                .confirm_purge(Uuid::now_v7(), owner_id, now)
                .is_none()
        );
        assert!(
            company
                .confirm_purge(request_id, other_owner, now)
                .is_none()
        );
        let owner_member = company.active_member_of(owner_id).unwrap().id();
        company
            .change_member_access(owner_member, Role::Restricted, BTreeSet::new())
            .unwrap();
        assert!(company.confirm_purge(request_id, owner_id, now).is_none());
        assert_eq!(
            company.purge_request().unwrap().status(),
            CompanyPurgeStatus::AwaitingCode
        );
    }

    #[test]
    fn a_scheduled_purge_is_not_confirmed_twice() {
        let owner_id = Uuid::now_v7();
        let (mut company, request_id) = requested(owner_id);
        let now = Utc::now();
        company.confirm_purge(request_id, owner_id, now).unwrap();

        assert!(
            company
                .confirm_purge(request_id, owner_id, now + TimeDelta::hours(1))
                .is_none()
        );
        assert_eq!(
            company.purge_request().unwrap().purge_at(),
            Some(now + TimeDelta::hours(24))
        );
    }

    #[test]
    fn any_owner_cancels_and_is_kept_as_who_canceled() {
        let owner_id = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let mut company = scheduled(owner_id, Utc::now());
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();

        assert_eq!(
            company.cancel_purge(other_owner).unwrap(),
            Some(CompanyPurgeStatus::Scheduled)
        );
        let request = company.purge_request().unwrap();
        assert_eq!(request.status(), CompanyPurgeStatus::Canceled);
        assert_eq!(request.canceled_by(), Some(other_owner));
    }

    #[test]
    fn there_is_nothing_to_cancel_without_a_request() {
        let mut company = company(Uuid::now_v7());

        assert_eq!(company.cancel_purge(Uuid::now_v7()).unwrap(), None);
    }

    #[test]
    fn a_purge_starts_only_once_its_date_has_passed() {
        let owner_id = Uuid::now_v7();
        let now = Utc::now();
        let mut company = scheduled(owner_id, now);

        assert_eq!(company.start_purge(now + TimeDelta::hours(23)), None);
        assert!(company.deleted_at().is_none());
    }

    #[test]
    fn starting_removes_the_company_and_exports() {
        let owner_id = Uuid::now_v7();
        let now = Utc::now();
        let mut company = scheduled(owner_id, now);

        let start = company.start_purge(now + TimeDelta::hours(24));

        assert_eq!(start, Some(PurgeStart::Started { removed_now: true }));
        assert!(company.deleted_at().is_some());
        assert!(company.is_exporting());
    }

    #[test]
    fn a_started_purge_is_not_cancelable() {
        let owner_id = Uuid::now_v7();
        let now = Utc::now();
        let mut company = scheduled(owner_id, now);
        company.start_purge(now + TimeDelta::hours(24)).unwrap();

        match company.cancel_purge(owner_id) {
            Err(DomainError::Rule { code, message }) => {
                assert_eq!(code, "purge_not_cancelable");
                assert_eq!(
                    message,
                    "A exportação da companhia já começou e o pedido não pode mais ser cancelado."
                );
            }
            other => panic!("expected purge_not_cancelable, got {other:?}"),
        }
        assert!(company.is_exporting());
    }

    #[test]
    fn starting_a_removed_company_only_exports() {
        let owner_id = Uuid::now_v7();
        let now = Utc::now();
        let mut company = scheduled(owner_id, now);
        company.remove();
        let removed_at = company.deleted_at();

        let start = company.start_purge(now + TimeDelta::hours(25));

        assert_eq!(start, Some(PurgeStart::Started { removed_now: false }));
        assert_eq!(company.deleted_at(), removed_at);
        assert!(company.is_exporting());
    }

    #[test]
    fn starting_cancels_when_whoever_asked_is_no_longer_an_owner() {
        let owner_id = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let now = Utc::now();
        let mut company = scheduled(owner_id, now);
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        let asked = company.active_member_of(owner_id).unwrap().id();
        company.remove_member(asked).unwrap();

        let start = company.start_purge(now + TimeDelta::hours(24));

        assert_eq!(start, Some(PurgeStart::Canceled));
        let request = company.purge_request().unwrap();
        assert_eq!(request.status(), CompanyPurgeStatus::Canceled);
        assert!(request.canceled_by().is_none());
        assert!(company.deleted_at().is_none());
    }

    #[test]
    fn owner_ids_are_the_active_owners() {
        let owner_id = Uuid::now_v7();
        let mut company = company(owner_id);
        let second = Uuid::now_v7();
        company
            .add_member(second, Role::Owner, BTreeSet::new())
            .unwrap();
        company
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap();
        let left = Uuid::now_v7();
        let left_member = company
            .add_member(left, Role::Owner, BTreeSet::new())
            .unwrap()
            .id();
        company.remove_member(left_member).unwrap();

        assert_eq!(company.owner_ids(), [owner_id, second]);
    }

    #[test]
    fn a_request_still_awaiting_its_code_never_starts() {
        let owner_id = Uuid::now_v7();
        let (mut company, _) = requested(owner_id);

        assert_eq!(company.start_purge(Utc::now() + TimeDelta::days(30)), None);
        assert_eq!(
            company.purge_request().unwrap().status(),
            CompanyPurgeStatus::AwaitingCode
        );
        assert!(company.deleted_at().is_none());
    }

    #[test]
    fn a_canceled_request_is_neither_confirmed_nor_started() {
        let owner_id = Uuid::now_v7();
        let now = Utc::now();
        let mut company = scheduled(owner_id, now);
        let request_id = company.purge_request().unwrap().id();
        company.cancel_purge(owner_id).unwrap().unwrap();

        assert!(company.confirm_purge(request_id, owner_id, now).is_none());
        assert_eq!(company.start_purge(now + TimeDelta::days(2)), None);
        assert_eq!(
            company.purge_request().unwrap().status(),
            CompanyPurgeStatus::Canceled
        );
        assert!(company.deleted_at().is_none());
    }

    #[test]
    fn a_canceled_request_cannot_be_canceled_again() {
        let owner_id = Uuid::now_v7();
        let mut company = scheduled(owner_id, Utc::now());
        company.cancel_purge(owner_id).unwrap().unwrap();

        assert_eq!(company.cancel_purge(Uuid::now_v7()).unwrap(), None);
        assert_eq!(
            company.purge_request().unwrap().canceled_by(),
            Some(owner_id)
        );
    }

    #[test]
    fn a_new_request_is_accepted_after_a_cancel() {
        let owner_id = Uuid::now_v7();
        let mut company = scheduled(owner_id, Utc::now());
        let first = company.purge_request().unwrap().id();
        company.cancel_purge(owner_id).unwrap().unwrap();

        let second = company
            .request_purge(owner_id, Channel::WhatsApp)
            .unwrap()
            .clone();

        assert_ne!(second.id(), first);
        assert_eq!(second.status(), CompanyPurgeStatus::AwaitingCode);
        assert!(second.canceled_by().is_none());
    }

    #[test]
    fn a_started_purge_does_not_start_again() {
        let owner_id = Uuid::now_v7();
        let now = Utc::now();
        let mut company = scheduled(owner_id, now);
        let later = now + TimeDelta::hours(25);
        company.start_purge(later).unwrap();
        let removed_at = company.deleted_at();

        assert_eq!(company.start_purge(later + TimeDelta::hours(1)), None);
        assert!(company.is_exporting());
        assert_eq!(company.deleted_at(), removed_at);
    }

    #[test]
    fn starting_keeps_every_member_for_the_export() {
        let owner_id = Uuid::now_v7();
        let now = Utc::now();
        let mut company = scheduled(owner_id, now);
        company
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap();
        let members = company.members().to_vec();

        company.start_purge(now + TimeDelta::hours(24)).unwrap();

        assert_eq!(company.members(), members);
    }

    #[test]
    fn confirming_needs_the_user_to_still_be_a_member() {
        let owner_id = Uuid::now_v7();
        let other_owner = Uuid::now_v7();
        let (mut company, request_id) = requested(owner_id);
        company
            .add_member(other_owner, Role::Owner, BTreeSet::new())
            .unwrap();
        let asked = company.active_member_of(owner_id).unwrap().id();
        company.remove_member(asked).unwrap();

        assert!(
            company
                .confirm_purge(request_id, owner_id, Utc::now())
                .is_none()
        );
        assert_eq!(
            company.purge_request().unwrap().status(),
            CompanyPurgeStatus::AwaitingCode
        );
    }

    #[test]
    fn restore_rejects_a_purge_request_of_another_company() {
        let source = company(Uuid::now_v7());
        let (other, _) = requested(Uuid::now_v7());

        assert!(matches!(
            Company::restore(CompanyRecord {
                id: source.id(),
                name: source.name().to_string(),
                document: source.document().clone(),
                kind: source.kind(),
                assistant_enabled: false,
                version: 1,
                created_at: source.created_at(),
                deleted_at: None,
                members: source.members().to_vec(),
                purge_request: other.purge_request().cloned(),
            }),
            Err(DomainError::Invalid {
                field: "purge_request",
                ..
            })
        ));
    }
}
