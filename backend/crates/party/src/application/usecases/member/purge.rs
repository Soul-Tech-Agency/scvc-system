use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, EventEnvelope, MemberRemoved};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::snapshot;
use crate::application::repositories::{CompanyRepository, MemberDetails, MemberRepository};

pub(crate) struct PurgeMemberRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct PurgeMemberResponse {
    pub(crate) data: MemberDetails,
}

pub(crate) struct PurgeMemberUseCase {
    company_repository: Arc<dyn CompanyRepository>,
    member_repository: Arc<dyn MemberRepository>,
}

impl PurgeMemberUseCase {
    pub(crate) fn new(
        company_repository: Arc<dyn CompanyRepository>,
        member_repository: Arc<dyn MemberRepository>,
    ) -> Self {
        Self {
            company_repository,
            member_repository,
        }
    }

    pub(crate) async fn handle(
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
        let details = self
            .member_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("member"))?;
        let purged = company.purge_member(details.member.id())?;

        let action = ActionPerformed::new(actor, "party.member.purge", "member", purged.id())
            .before(snapshot(&purged))
            .subject_ids([purged.user_id()]);
        let events: Vec<EventEnvelope> = if purged.is_active() {
            vec![EventEnvelope::new(
                actor,
                &MemberRemoved {
                    company_id: company.id(),
                    user_id: purged.user_id(),
                },
            )]
        } else {
            Vec::new()
        };
        self.company_repository
            .save(&company, &action, &events)
            .await?;

        Ok(PurgeMemberResponse { data: details })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::member::tests::{Setup, setup};
    use crate::application::usecases::support::{
        is_forbidden, is_not_found, owner, restricted, rule_code,
    };
    use crate::enterprise::entities::company::tests::with_member;
    use crate::enterprise::value_objects::Role;

    fn usecase(setup: &Setup) -> PurgeMemberUseCase {
        PurgeMemberUseCase::new(setup.fake.clone(), setup.fake.clone())
    }

    #[tokio::test]
    async fn an_owner_purges_a_member() {
        let setup = setup(Role::Restricted);

        let details = usecase(&setup)
            .handle(
                &owner(setup.company.id(), setup.owner_user_id),
                PurgeMemberRequest {
                    id: setup.member_id,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(details.member.id(), setup.member_id);
        assert!(setup.stored().member(setup.member_id).is_none());
        let action = &setup.fake.actions()[0];
        assert_eq!(action.action, "party.member.purge");
        assert!(action.after.is_none());
        let removed = setup.fake.events()[0].decode::<MemberRemoved>().unwrap();
        assert_eq!(
            (removed.company_id, removed.user_id),
            (setup.company.id(), setup.user_id)
        );
    }

    #[tokio::test]
    async fn purges_a_removed_member() {
        let setup = setup(Role::Restricted);
        let mut company = setup.company.clone();
        company.remove_member(setup.member_id, Utc::now()).unwrap();
        setup.fake.state().companies = vec![company];

        let result = usecase(&setup)
            .handle(
                &owner(setup.company.id(), setup.owner_user_id),
                PurgeMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(result.is_ok());
        assert!(setup.stored().member(setup.member_id).is_none());
        assert_eq!(setup.fake.actions()[0].action, "party.member.purge");
        assert!(setup.fake.events().is_empty());
    }

    #[tokio::test]
    async fn purging_an_old_membership_keeps_the_readmitted_member_and_publishes_nothing() {
        let setup = setup(Role::Restricted);
        let mut company = setup.company.clone();
        company.remove_member(setup.member_id, Utc::now()).unwrap();
        let readmitted = with_member(company, setup.user_id, Role::Restricted);
        let active_id = readmitted
            .members()
            .iter()
            .find(|m| m.user_id() == setup.user_id && m.is_active())
            .unwrap()
            .id();
        setup.fake.state().companies = vec![readmitted];

        let result = usecase(&setup)
            .handle(
                &owner(setup.company.id(), setup.owner_user_id),
                PurgeMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(result.is_ok());
        let stored = setup.stored();
        assert!(stored.member(setup.member_id).is_none());
        assert!(stored.active_member(active_id).is_some());
        assert!(setup.fake.events().is_empty());
    }

    #[tokio::test]
    async fn only_an_owner_can_purge() {
        let setup = setup(Role::Restricted);
        let actor = restricted(setup.company.id(), uuid::Uuid::now_v7(), crate::PERMISSIONS);

        let result = usecase(&setup)
            .handle(
                &actor,
                PurgeMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn the_last_owner_cannot_be_purged() {
        let setup = setup(Role::Restricted);

        let result = usecase(&setup)
            .handle(
                &owner(setup.company.id(), setup.owner_user_id),
                PurgeMemberRequest {
                    id: setup.owner_member_id,
                },
            )
            .await;

        assert_eq!(rule_code(&result), Some("last_owner"));
    }

    #[tokio::test]
    async fn a_member_of_another_company_is_not_found() {
        let setup = setup(Role::Restricted);
        let other = crate::enterprise::entities::company::tests::company(setup.owner_user_id);
        setup.fake.add_company(other.clone());

        let result = usecase(&setup)
            .handle(
                &owner(other.id(), setup.owner_user_id),
                PurgeMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(is_not_found(&result));
    }
}
