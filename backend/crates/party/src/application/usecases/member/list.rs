use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::visible_to;
use crate::application::repositories::{MemberDetails, MemberRepository};

pub(crate) struct ListMembersRequest {
    pub(crate) page: PageRequest,
}

pub(crate) struct ListMembersResponse {
    pub(crate) data: Vec<MemberDetails>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListMembersUseCase {
    member_repository: Arc<dyn MemberRepository>,
}

impl ListMembersUseCase {
    pub(crate) fn new(member_repository: Arc<dyn MemberRepository>) -> Self {
        Self { member_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: ListMembersRequest,
    ) -> Result<ListMembersResponse, UseCaseError> {
        actor.require("member:read")?;

        let page = self
            .member_repository
            .list(actor.company_id(), &request.page)
            .await?;

        Ok(ListMembersResponse {
            data: page
                .items
                .into_iter()
                .map(|details| visible_to(actor, details))
                .collect(),
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::enterprise::entities::company::tests::{company, with_member};
    use crate::enterprise::entities::user::tests::{user, user_with};
    use crate::enterprise::value_objects::Role;

    fn request() -> ListMembersRequest {
        ListMembersRequest {
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_the_active_companys_members() {
        let fake = FakeParty::new();
        let owner_user = user();
        let member_user = user_with("bia@example.com", "+5514988887777", "11222333000181");
        let company = with_member(company(owner_user.id()), member_user.id(), Role::Restricted);
        fake.add_user(owner_user.clone());
        fake.add_user(member_user);
        fake.add_company(company.clone());
        fake.add_company(crate::enterprise::entities::company::tests::company(
            Uuid::now_v7(),
        ));
        let usecase = ListMembersUseCase::new(fake);

        let response = usecase
            .handle(&owner(company.id(), owner_user.id()), request())
            .await
            .unwrap();

        assert_eq!(response.meta.total, 2);
        assert!(response.data.iter().all(|d| d.phone.is_some()));
    }

    #[tokio::test]
    async fn member_read_does_not_see_phones() {
        let fake = FakeParty::new();
        let owner_user = user();
        let company = company(owner_user.id());
        fake.add_user(owner_user);
        fake.add_company(company.clone());
        let usecase = ListMembersUseCase::new(fake);

        let response = usecase
            .handle(
                &restricted(company.id(), Uuid::now_v7(), &["member:read"]),
                request(),
            )
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert!(response.data[0].phone.is_none());
    }

    #[tokio::test]
    async fn requires_member_read() {
        let usecase = ListMembersUseCase::new(FakeParty::new());

        let result = usecase
            .handle(&restricted(Uuid::now_v7(), Uuid::now_v7(), &[]), request())
            .await;

        assert!(is_forbidden(&result));
    }
}
