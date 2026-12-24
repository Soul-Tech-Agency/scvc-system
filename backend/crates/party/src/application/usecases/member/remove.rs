use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{member_json, member_removed};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::member::Member;

pub struct RemoveMemberRequest {
    pub id: Uuid,
}

pub struct RemoveMemberResponse {
    pub data: Member,
}

pub struct RemoveMemberUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl RemoveMemberUseCase {
    pub fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveMemberRequest,
    ) -> Result<RemoveMemberResponse, UseCaseError> {
        let can_delete = actor.has("member:delete");

        let mut company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        let target = company.active_member(request.id).cloned();
        let is_self = target
            .as_ref()
            .is_some_and(|member| Some(member.user_id()) == actor.user_id());
        if !can_delete && !is_self {
            return Err(UseCaseError::Forbidden("member:delete"));
        }

        let target = target.ok_or(UseCaseError::NotFound("member"))?;
        if target.is_owner() {
            actor.require_owner()?;
        }

        let member = company.remove_member(target.id())?.clone();
        let action = ActionPerformed::new(actor, "party.member.remove", "member", member.id())
            .before(member_json(&target))
            .after(member_json(&member))
            .subject_ids([member.user_id()]);
        let event = member
            .deleted_at()
            .map(|removed_at| member_removed(actor, &member, removed_at));
        self.company_repository
            .save(&company, &action, event.as_slice())
            .await?;

        Ok(RemoveMemberResponse { data: member })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::DomainError;
    use shared_kernel::events::MemberRemoved;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{
        company_owned_by, decode, owner_of, restricted_in,
    };
    use crate::enterprise::entities::company::Company;
    use crate::enterprise::value_objects::member::role::Role;

    struct Setup {
        owner_id: Uuid,
        member: Member,
        company: Company,
        companies: Arc<FakeCompanyRepository>,
        usecase: RemoveMemberUseCase,
    }

    fn setup(role: Role) -> Setup {
        let owner_id = Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        let member = company
            .add_member(Uuid::now_v7(), role, BTreeSet::new())
            .unwrap()
            .clone();
        let companies = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let usecase = RemoveMemberUseCase::new(companies.clone());
        Setup {
            owner_id,
            member,
            company,
            companies,
            usecase,
        }
    }

    fn request(id: Uuid) -> RemoveMemberRequest {
        RemoveMemberRequest { id }
    }

    fn assert_published(s: &Setup, removed: &Member) {
        let events = s.companies.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            decode::<MemberRemoved>(&events[0]),
            MemberRemoved {
                company_id: s.company.id(),
                user_id: s.member.user_id(),
                removed_at: removed.deleted_at().unwrap(),
            }
        );
    }

    #[tokio::test]
    async fn a_member_with_member_delete_removes_a_member() {
        let s = setup(Role::Restricted);
        let actor = restricted_in(&s.company, Uuid::now_v7(), &["member:delete"]);

        let removed = s
            .usecase
            .handle(&actor, request(s.member.id()))
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        let stored = s.companies.stored(s.company.id()).unwrap();
        assert!(stored.active_member(s.member.id()).is_none());
        let action = &s.companies.actions()[0];
        assert_eq!(action.action, "party.member.remove");
        assert_eq!(action.subject_ids, [s.member.user_id()]);
        assert_published(&s, &removed);
    }

    #[tokio::test]
    async fn any_member_leaves_the_company_without_member_delete() {
        let s = setup(Role::Restricted);
        let actor = restricted_in(&s.company, s.member.user_id(), &[]);

        let left = s
            .usecase
            .handle(&actor, request(s.member.id()))
            .await
            .unwrap()
            .data;

        assert_published(&s, &left);
    }

    #[tokio::test]
    async fn the_last_owner_cannot_leave() {
        let s = setup(Role::Restricted);
        let owner = s.company.active_member_of(s.owner_id).unwrap().id();

        assert!(matches!(
            s.usecase
                .handle(&owner_of(&s.company, s.owner_id), request(owner))
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "last_owner",
                ..
            }))
        ));
        assert!(s.companies.actions().is_empty());
        assert!(s.companies.events().is_empty());
    }

    #[tokio::test]
    async fn an_owner_leaves_when_another_owner_remains() {
        let s = setup(Role::Owner);
        let owner = s.company.active_member_of(s.owner_id).unwrap().id();

        assert!(
            s.usecase
                .handle(&owner_of(&s.company, s.owner_id), request(owner))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_remove_an_owner() {
        let s = setup(Role::Owner);
        let actor = restricted_in(&s.company, Uuid::now_v7(), &["member:delete"]);

        assert!(matches!(
            s.usecase.handle(&actor, request(s.member.id())).await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }

    #[tokio::test]
    async fn without_member_delete_another_member_cannot_be_removed() {
        let s = setup(Role::Restricted);
        let actor = restricted_in(&s.company, Uuid::now_v7(), &["member:read"]);

        assert!(matches!(
            s.usecase.handle(&actor, request(s.member.id())).await,
            Err(UseCaseError::Forbidden("member:delete"))
        ));
    }

    #[tokio::test]
    async fn without_member_delete_an_unknown_member_is_forbidden() {
        let s = setup(Role::Restricted);
        let actor = restricted_in(&s.company, Uuid::now_v7(), &[]);

        assert!(matches!(
            s.usecase.handle(&actor, request(Uuid::now_v7())).await,
            Err(UseCaseError::Forbidden(_))
        ));
    }

    #[tokio::test]
    async fn a_member_of_another_company_is_not_found() {
        let s = setup(Role::Restricted);
        let mut other = company_owned_by(Uuid::now_v7());
        let stranger = other
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();

        assert!(matches!(
            s.usecase
                .handle(&owner_of(&s.company, s.owner_id), request(stranger))
                .await,
            Err(UseCaseError::NotFound("member"))
        ));
    }

    #[tokio::test]
    async fn a_removed_member_cannot_be_removed_again() {
        let s = setup(Role::Restricted);
        let actor = owner_of(&s.company, s.owner_id);
        s.usecase
            .handle(&actor, request(s.member.id()))
            .await
            .unwrap();
        let company = s.companies.stored(s.company.id()).unwrap();
        let companies = Arc::new(FakeCompanyRepository::with(vec![company]));
        let usecase = RemoveMemberUseCase::new(companies.clone());

        assert!(matches!(
            usecase.handle(&actor, request(s.member.id())).await,
            Err(UseCaseError::NotFound("member"))
        ));
        assert!(companies.events().is_empty());
    }

    #[tokio::test]
    async fn audits_the_member_before_and_after_with_the_user_as_subject() {
        let s = setup(Role::Restricted);

        s.usecase
            .handle(&owner_of(&s.company, s.owner_id), request(s.member.id()))
            .await
            .unwrap();

        let action = &s.companies.actions()[0];
        assert_eq!(action.entity, "member");
        assert_eq!(action.entity_id, s.member.id());
        assert_eq!(action.company_id, Some(s.company.id()));
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["deleted_at"].is_null());
        assert_eq!(action.subject_ids, [s.member.user_id()]);
    }

    #[tokio::test]
    async fn a_removed_company_is_not_found() {
        let s = setup(Role::Restricted);
        let mut company = s.companies.stored(s.company.id()).unwrap();
        company.remove();
        let usecase =
            RemoveMemberUseCase::new(Arc::new(FakeCompanyRepository::with(vec![company])));

        assert!(matches!(
            usecase
                .handle(&owner_of(&s.company, s.owner_id), request(s.member.id()))
                .await,
            Err(UseCaseError::NotFound("company"))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_needs_member_delete_because_it_has_no_membership_to_leave() {
        let s = setup(Role::Restricted);
        let without = Actor::integration(None, Uuid::now_v7(), s.company.id(), BTreeSet::new());
        let with = Actor::integration(
            None,
            Uuid::now_v7(),
            s.company.id(),
            ["member:delete".to_string()].into_iter().collect(),
        );

        assert!(matches!(
            s.usecase.handle(&without, request(s.member.id())).await,
            Err(UseCaseError::Forbidden("member:delete"))
        ));
        assert!(
            s.usecase
                .handle(&with, request(s.member.id()))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn an_owner_who_leaves_is_audited_as_the_actor_and_subject() {
        let s = setup(Role::Owner);
        let owner = s.company.active_member_of(s.owner_id).unwrap();

        s.usecase
            .handle(&owner_of(&s.company, s.owner_id), request(owner.id()))
            .await
            .unwrap();

        let action = &s.companies.actions()[0];
        assert_eq!(action.actor, shared_kernel::CallerKind::User(s.owner_id));
        assert_eq!(action.subject_ids, [s.owner_id]);
    }

    #[tokio::test]
    async fn a_member_without_member_delete_cannot_remove_an_owner() {
        let s = setup(Role::Restricted);
        let owner = s.company.active_member_of(s.owner_id).unwrap().id();
        let actor = restricted_in(&s.company, s.member.user_id(), &[]);

        assert!(matches!(
            s.usecase.handle(&actor, request(owner)).await,
            Err(UseCaseError::Forbidden("member:delete"))
        ));
        assert!(s.companies.actions().is_empty());
    }
}
