use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{member_json, member_removed};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::member::Member;

pub struct PurgeMemberRequest {
    pub id: Uuid,
}

pub struct PurgeMemberResponse {
    pub data: Member,
}

pub struct PurgeMemberUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl PurgeMemberUseCase {
    pub fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeMemberRequest,
    ) -> Result<PurgeMemberResponse, UseCaseError> {
        actor.require_owner()?;

        let mut company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        if company.member(request.id).is_none() {
            return Err(UseCaseError::NotFound("member"));
        }

        let member = company.purge_member(request.id, Utc::now())?;
        let action = ActionPerformed::new(actor, "party.member.purge", "member", member.id())
            .before(member_json(&member))
            .subject_ids([member.user_id()]);
        let event = member
            .is_active()
            .then(|| member_removed(actor, &member, Utc::now()));
        self.company_repository
            .save(&company, &action, event.as_slice())
            .await?;

        Ok(PurgeMemberResponse { data: member })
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

    fn setup() -> (Uuid, Company, Member, Arc<FakeCompanyRepository>) {
        let owner_id = Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        let member = company
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .clone();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        (owner_id, company, member, repository)
    }

    #[tokio::test]
    async fn the_owner_purges_a_member() {
        let (owner_id, company, member, repository) = setup();

        let purged = PurgeMemberUseCase::new(repository.clone())
            .handle(
                &owner_of(&company, owner_id),
                PurgeMemberRequest { id: member.id() },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purged, member);
        assert!(
            repository
                .stored(company.id())
                .unwrap()
                .member(member.id())
                .is_none()
        );
        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.member.purge");
        assert_eq!(action.after, None);
        assert_eq!(action.subject_ids, [member.user_id()]);
    }

    #[tokio::test]
    async fn purging_a_removed_member_publishes_nothing() {
        let (owner_id, mut company, member, _) = setup();
        company.remove_member(member.id()).unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(
            PurgeMemberUseCase::new(repository.clone())
                .handle(
                    &owner_of(&company, owner_id),
                    PurgeMemberRequest { id: member.id() },
                )
                .await
                .is_ok()
        );
        assert_eq!(repository.actions().len(), 1);
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn purging_the_old_row_of_a_member_added_again_publishes_nothing() {
        let (owner_id, mut company, member, _) = setup();
        company.remove_member(member.id()).unwrap();
        let again = company
            .add_member(member.user_id(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        PurgeMemberUseCase::new(repository.clone())
            .handle(
                &owner_of(&company, owner_id),
                PurgeMemberRequest { id: member.id() },
            )
            .await
            .unwrap();

        let stored = repository.stored(company.id()).unwrap();
        assert!(stored.member(member.id()).is_none());
        assert!(stored.active_member(again).is_some());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn the_last_owner_cannot_be_purged() {
        let (owner_id, company, _, repository) = setup();
        let owner = company.active_member_of(owner_id).unwrap().id();

        assert!(matches!(
            PurgeMemberUseCase::new(repository.clone())
                .handle(
                    &owner_of(&company, owner_id),
                    PurgeMemberRequest { id: owner }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "last_owner",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn who_created_the_company_is_not_purged_on_its_first_day() {
        let (owner_id, mut company, _, _) = setup();
        let second = Uuid::now_v7();
        company
            .add_member(second, Role::Owner, BTreeSet::new())
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let creator = company.active_member_of(owner_id).unwrap().id();

        assert!(matches!(
            PurgeMemberUseCase::new(repository.clone())
                .handle(
                    &owner_of(&company, second),
                    PurgeMemberRequest { id: creator }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "company_too_recent",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn only_the_owner_can_purge() {
        let (_, company, member, repository) = setup();
        let actor = restricted_in(&company, Uuid::now_v7(), &["member:delete"]);

        assert!(matches!(
            PurgeMemberUseCase::new(repository)
                .handle(&actor, PurgeMemberRequest { id: member.id() })
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
    }

    #[tokio::test]
    async fn an_unknown_member_is_not_found() {
        let (owner_id, company, _, repository) = setup();

        assert!(matches!(
            PurgeMemberUseCase::new(repository)
                .handle(
                    &owner_of(&company, owner_id),
                    PurgeMemberRequest { id: Uuid::now_v7() },
                )
                .await,
            Err(UseCaseError::NotFound("member"))
        ));
    }

    #[tokio::test]
    async fn a_member_of_another_company_is_not_found() {
        let (owner_id, company, _, repository) = setup();
        let mut other = company_owned_by(Uuid::now_v7());
        let stranger = other
            .add_member(Uuid::now_v7(), Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();

        assert!(matches!(
            PurgeMemberUseCase::new(repository.clone())
                .handle(
                    &owner_of(&company, owner_id),
                    PurgeMemberRequest { id: stranger }
                )
                .await,
            Err(UseCaseError::NotFound("member"))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn an_owner_is_purged_while_another_owner_remains() {
        let owner_id = Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        let second = company
            .add_member(Uuid::now_v7(), Role::Owner, BTreeSet::new())
            .unwrap()
            .id();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let purged = PurgeMemberUseCase::new(repository.clone())
            .handle(
                &owner_of(&company, owner_id),
                PurgeMemberRequest { id: second },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(purged.id(), second);
        assert_eq!(repository.stored(company.id()).unwrap().members().len(), 1);
    }

    #[tokio::test]
    async fn audits_the_purge_with_the_user_as_subject_and_publishes_member_removed() {
        let (owner_id, company, member, repository) = setup();
        let before = Utc::now();

        PurgeMemberUseCase::new(repository.clone())
            .handle(
                &owner_of(&company, owner_id),
                PurgeMemberRequest { id: member.id() },
            )
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.entity, "member");
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(
            action.before.as_ref().unwrap()["user_id"],
            member.user_id().to_string()
        );
        assert_eq!(action.subject_ids, [member.user_id()]);
        let events = repository.events();
        assert_eq!(events.len(), 1);
        let removed = decode::<MemberRemoved>(&events[0]);
        assert_eq!(removed.company_id, company.id());
        assert_eq!(removed.user_id, member.user_id());
        assert!(removed.removed_at >= before && removed.removed_at <= Utc::now());
    }
}
