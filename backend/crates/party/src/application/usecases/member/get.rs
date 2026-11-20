use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::visible_to;
use crate::application::repositories::{MemberDetails, MemberRepository};

pub(crate) struct GetMemberRequest {
    pub(crate) id: Uuid,
}

pub(crate) struct GetMemberResponse {
    pub(crate) data: MemberDetails,
}

pub(crate) struct GetMemberUseCase {
    member_repository: Arc<dyn MemberRepository>,
}

impl GetMemberUseCase {
    pub(crate) fn new(member_repository: Arc<dyn MemberRepository>) -> Self {
        Self { member_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: GetMemberRequest,
    ) -> Result<GetMemberResponse, UseCaseError> {
        actor.require("member:read")?;

        let details = self
            .member_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .filter(|details| details.member.is_active())
            .ok_or(UseCaseError::NotFound("member"))?;

        Ok(GetMemberResponse {
            data: visible_to(actor, details),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, is_not_found, owner, restricted};
    use crate::enterprise::entities::Company;
    use crate::enterprise::entities::company::tests::{company, with_member};
    use crate::enterprise::entities::user::tests::{user, user_with};
    use crate::enterprise::value_objects::Role;

    struct Setup {
        fake: Arc<FakeParty>,
        company: Company,
        owner_id: Uuid,
        member_id: Uuid,
    }

    fn setup() -> Setup {
        let fake = FakeParty::new();
        let owner_user = user();
        let member_user = user_with("bia@example.com", "+5514988887777", "11222333000181");
        let company = with_member(company(owner_user.id()), member_user.id(), Role::Restricted);
        let member_id = company
            .members()
            .iter()
            .find(|m| m.user_id() == member_user.id())
            .unwrap()
            .id();
        fake.add_user(owner_user.clone());
        fake.add_user(member_user);
        fake.add_company(company.clone());
        Setup {
            fake,
            company,
            owner_id: owner_user.id(),
            member_id,
        }
    }

    #[tokio::test]
    async fn an_owner_sees_name_email_and_phone() {
        let setup = setup();
        let usecase = GetMemberUseCase::new(setup.fake.clone());

        let details = usecase
            .handle(
                &owner(setup.company.id(), setup.owner_id),
                GetMemberRequest {
                    id: setup.member_id,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(details.name, "Ana");
        assert_eq!(details.email.as_str(), "bia@example.com");
        assert!(details.phone.is_some());
    }

    #[tokio::test]
    async fn member_contact_read_sees_the_phone() {
        let setup = setup();
        let usecase = GetMemberUseCase::new(setup.fake.clone());

        let details = usecase
            .handle(
                &restricted(
                    setup.company.id(),
                    Uuid::now_v7(),
                    &["member:read", "member_contact:read"],
                ),
                GetMemberRequest {
                    id: setup.member_id,
                },
            )
            .await
            .unwrap()
            .data;

        assert!(details.phone.is_some());
    }

    #[tokio::test]
    async fn a_member_sees_their_own_phone() {
        let setup = setup();
        let member_user_id = setup.company.member(setup.member_id).unwrap().user_id();
        let usecase = GetMemberUseCase::new(setup.fake.clone());

        let details = usecase
            .handle(
                &restricted(setup.company.id(), member_user_id, &["member:read"]),
                GetMemberRequest {
                    id: setup.member_id,
                },
            )
            .await
            .unwrap()
            .data;

        assert!(details.phone.is_some());
    }

    #[tokio::test]
    async fn member_read_sees_name_and_email_only() {
        let setup = setup();
        let usecase = GetMemberUseCase::new(setup.fake.clone());

        let details = usecase
            .handle(
                &restricted(setup.company.id(), Uuid::now_v7(), &["member:read"]),
                GetMemberRequest {
                    id: setup.member_id,
                },
            )
            .await
            .unwrap()
            .data;

        assert_eq!(details.email.as_str(), "bia@example.com");
        assert!(details.phone.is_none());
    }

    #[tokio::test]
    async fn requires_member_read() {
        let setup = setup();
        let usecase = GetMemberUseCase::new(setup.fake.clone());

        let result = usecase
            .handle(
                &restricted(setup.company.id(), Uuid::now_v7(), &[]),
                GetMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(is_forbidden(&result));
    }

    #[tokio::test]
    async fn a_member_of_another_company_is_not_found() {
        let setup = setup();
        let usecase = GetMemberUseCase::new(setup.fake.clone());

        let result = usecase
            .handle(
                &owner(Uuid::now_v7(), setup.owner_id),
                GetMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(is_not_found(&result));
    }

    #[tokio::test]
    async fn a_removed_member_is_not_found() {
        let setup = setup();
        let mut company = setup.company.clone();
        company.remove_member(setup.member_id, Utc::now()).unwrap();
        setup.fake.state().companies = vec![company];
        let usecase = GetMemberUseCase::new(setup.fake.clone());

        let result = usecase
            .handle(
                &owner(setup.company.id(), setup.owner_id),
                GetMemberRequest {
                    id: setup.member_id,
                },
            )
            .await;

        assert!(is_not_found(&result));
    }
}
