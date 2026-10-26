use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::member_repository::{
    MemberDetails, MemberRepository,
};

pub struct GetMemberRequest {
    pub id: Uuid,
}

pub struct GetMemberResponse {
    pub data: MemberDetails,
}

pub struct GetMemberUseCase {
    member_repository: Arc<dyn MemberRepository>,
}

impl GetMemberUseCase {
    pub fn new(member_repository: Arc<dyn MemberRepository>) -> Self {
        Self { member_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetMemberRequest,
    ) -> Result<GetMemberResponse, UseCaseError> {
        actor.require("member:read")?;

        let member = self
            .member_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("member"))?;

        Ok(GetMemberResponse { data: member })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::member_repository::FakeMemberRepository;
    use crate::application::usecases::fixtures::{ana, company_owned_by, restricted_in};
    use crate::enterprise::entities::company::Company;

    fn details(company: &Company) -> MemberDetails {
        let ana = ana();
        MemberDetails {
            member: company.members()[0].clone(),
            name: ana.name().to_string(),
            email: ana.email().cloned(),
            phone: ana.phone().clone(),
        }
    }

    #[tokio::test]
    async fn returns_the_member_with_the_users_contacts() {
        let company = company_owned_by(Uuid::now_v7());
        let expected = details(&company);
        let repository = Arc::new(FakeMemberRepository::with(vec![expected.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["member:read"]);

        let response = GetMemberUseCase::new(repository)
            .handle(
                &actor,
                GetMemberRequest {
                    id: expected.member.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, expected);
    }

    #[tokio::test]
    async fn requires_member_read() {
        let company = company_owned_by(Uuid::now_v7());
        let expected = details(&company);
        let repository = Arc::new(FakeMemberRepository::with(vec![expected.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &[]);

        assert!(matches!(
            GetMemberUseCase::new(repository)
                .handle(
                    &actor,
                    GetMemberRequest {
                        id: expected.member.id()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("member:read"))
        ));
    }

    #[tokio::test]
    async fn a_member_of_another_company_is_not_found() {
        let company = company_owned_by(Uuid::now_v7());
        let other = company_owned_by(Uuid::now_v7());
        let stranger = details(&other);
        let repository = Arc::new(FakeMemberRepository::with(vec![stranger.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["member:read"]);

        assert!(matches!(
            GetMemberUseCase::new(repository)
                .handle(
                    &actor,
                    GetMemberRequest {
                        id: stranger.member.id()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("member"))
        ));
    }
}
