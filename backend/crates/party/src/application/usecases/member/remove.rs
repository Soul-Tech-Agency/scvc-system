use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, EventEnvelope, MemberRemoved};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{snapshot, visible_to};
use crate::application::repositories::{CompanyRepository, MemberDetails, MemberRepository};
use crate::enterprise::value_objects::Role;

pub(crate) struct RemoveMemberRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct RemoveMemberResponse {
    pub(crate) data: MemberDetails,
}

pub(crate) struct RemoveMemberUseCase {
    company_repository: Arc<dyn CompanyRepository>,
    member_repository: Arc<dyn MemberRepository>,
}

impl RemoveMemberUseCase {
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
        request: RemoveMemberRequest,
    ) -> Result<RemoveMemberResponse, UseCaseError> {
        let mut company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        let target = company.active_member(request.id).cloned();
        let leaving = target
            .as_ref()
            .is_some_and(|member| Some(member.user_id()) == actor.user_id());
        if !leaving {
            actor.require("member:delete")?;
        }
        let target = target.ok_or(UseCaseError::NotFound("member"))?;
        if !leaving && target.role() == Role::Owner && !actor.is_owner() {
            return Err(UseCaseError::Forbidden("owner"));
        }

        company.remove_member(target.id(), Utc::now())?;
        let removed = company
            .member(target.id())
            .ok_or(UseCaseError::NotFound("member"))?
            .clone();

        let action = ActionPerformed::new(actor, "party.member.remove", "member", target.id())
            .before(snapshot(&target))
            .after(snapshot(&removed))
            .subject_ids([target.user_id()]);
        let event = EventEnvelope::new(
            actor,
            &MemberRemoved {
                company_id: company.id(),
                user_id: target.user_id(),
            },
        );
        self.company_repository
            .save(&company, &action, &[event])
            .await?;

        let details = self
            .member_repository
            .find_by_id(actor.company_id(), target.id())
            .await?
            .ok_or(UseCaseError::NotFound("member"))?;
        Ok(RemoveMemberResponse {
            data: visible_to(actor, details),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::member::tests::{Setup, setup};
    use crate::application::usecases::support::{
        is_forbidden, is_not_found, owner, restricted, rule_code,
    };

    fn usecase(setup: &Setup) -> RemoveMemberUseCase {
        RemoveMemberUseCase::new(setup.fake.clone(), setup.fake.clone())
    }

    #[tokio::test]
    async fn an_owner_removes_a_member() {
        let setup = setup(Role::Restricted);

        let details = usecase(&setup)
            .handle(
                &owner(setup.company.id(), setup.owner_user_id),
                RemoveMemberRequest {
                    id: setup.member_id,
                },
            )
            .await
            .unwrap()
            .data;

        assert!(details.member.deleted_at().is_some());
        assert!(setup.stored().active_member(setup.member_id).is_none());
        assert_eq!(setup.fake.actions()[0].action, "party.member.remove");
        let events = setup.fake.events();
        assert_eq!(events.len(), 1);
        let removed = events[0].decode::<MemberRemoved>().unwrap();
        assert_eq!(removed.company_id, setup.company.id());
        assert_eq!(removed.user_id, setup.user_id);
    }

    #[tokio::test]
    async fn member_delete_removes_a_restricted_member() {
        let setup = setup(Role::Restricted);
        let actor = restricted(setup.company.id(), uuid::Uuid::now_v7(), &["member:delete"]);

        let result = usecase(&setup)
            .handle(
                &actor,
                RemoveMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn requires_member_delete_to_remove_someone_else() {
        let setup = setup(Role::Restricted);
        let actor = restricted(setup.company.id(), uuid::Uuid::now_v7(), &["member:read"]);

        let result = usecase(&setup)
            .handle(
                &actor,
                RemoveMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn any_member_can_leave() {
        let setup = setup(Role::Restricted);
        let actor = restricted(setup.company.id(), setup.user_id, &[]);

        let result = usecase(&setup)
            .handle(
                &actor,
                RemoveMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(result.is_ok());
        assert!(setup.stored().active_member(setup.member_id).is_none());
        assert_eq!(
            setup.fake.events()[0]
                .decode::<MemberRemoved>()
                .unwrap()
                .user_id,
            setup.user_id
        );
    }

    #[tokio::test]
    async fn a_restricted_member_cannot_remove_an_owner() {
        let setup = setup(Role::Owner);
        let actor = restricted(setup.company.id(), uuid::Uuid::now_v7(), &["member:delete"]);

        let result = usecase(&setup)
            .handle(
                &actor,
                RemoveMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(is_forbidden(&result));
        assert!(setup.stored().is_owner(setup.user_id));
    }

    #[tokio::test]
    async fn the_last_owner_cannot_leave() {
        let setup = setup(Role::Restricted);

        let result = usecase(&setup)
            .handle(
                &owner(setup.company.id(), setup.owner_user_id),
                RemoveMemberRequest {
                    id: setup.owner_member_id,
                },
            )
            .await;

        assert_eq!(rule_code(&result), Some("last_owner"));
        assert!(setup.fake.events().is_empty());
    }

    #[tokio::test]
    async fn an_owner_leaves_when_another_owner_remains() {
        let setup = setup(Role::Owner);

        let result = usecase(&setup)
            .handle(
                &owner(setup.company.id(), setup.owner_user_id),
                RemoveMemberRequest {
                    id: setup.owner_member_id,
                },
            )
            .await;

        assert!(result.is_ok());
        assert!(!setup.stored().is_owner(setup.owner_user_id));
    }

    #[tokio::test]
    async fn a_member_of_another_company_is_not_found() {
        let setup = setup(Role::Restricted);
        let other = crate::enterprise::entities::company::tests::company(setup.owner_user_id);
        setup.fake.add_company(other.clone());

        let result = usecase(&setup)
            .handle(
                &owner(other.id(), setup.owner_user_id),
                RemoveMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(is_not_found(&result));
        assert!(setup.stored().active_member(setup.member_id).is_some());
    }
}
