use std::sync::Arc;

use shared_kernel::{Caller, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::CompanyRepository;
use crate::enterprise::entities::Company;

pub(crate) struct ListCompaniesRequest {
    pub(crate) page: PageRequest,
}

pub(crate) struct ListCompaniesResponse {
    pub(crate) data: Vec<Company>,
    pub(crate) meta: PageMeta,
}

pub(crate) struct ListCompaniesUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl ListCompaniesUseCase {
    pub(crate) fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub(crate) async fn handle(
        &self,
        caller: &Caller,
        request: ListCompaniesRequest,
    ) -> Result<ListCompaniesResponse, UseCaseError> {
        let user_id = caller.require_user()?;

        let page = self
            .company_repository
            .list_by_member(user_id, &request.page)
            .await?;

        Ok(ListCompaniesResponse {
            data: page.items,
            meta: PageMeta::new(&request.page, page.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{anonymous, user_caller};
    use crate::enterprise::entities::company::tests::{company, with_member};
    use crate::enterprise::value_objects::Role;

    fn request() -> ListCompaniesRequest {
        ListCompaniesRequest {
            page: PageRequest::new(None, None).unwrap(),
        }
    }

    #[tokio::test]
    async fn lists_only_the_companies_the_user_is_a_member_of() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let own = company(user_id);
        let shared = with_member(company(Uuid::now_v7()), user_id, Role::Restricted);
        fake.add_company(own.clone());
        fake.add_company(shared.clone());
        fake.add_company(company(Uuid::now_v7()));
        let usecase = ListCompaniesUseCase::new(fake);

        let response = usecase
            .handle(&user_caller(user_id), request())
            .await
            .unwrap();

        assert_eq!(response.meta.total, 2);
        let ids: Vec<Uuid> = response.data.iter().map(Company::id).collect();
        assert!(ids.contains(&own.id()));
        assert!(ids.contains(&shared.id()));
    }

    #[tokio::test]
    async fn leaves_out_removed_companies_and_memberships() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let mut removed = company(user_id);
        removed.remove(Utc::now());
        let mut left = with_member(company(Uuid::now_v7()), user_id, Role::Restricted);
        left.remove_user(user_id, Utc::now()).unwrap();
        fake.add_company(removed);
        fake.add_company(left);
        let usecase = ListCompaniesUseCase::new(fake);

        let response = usecase
            .handle(&user_caller(user_id), request())
            .await
            .unwrap();

        assert!(response.data.is_empty());
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let usecase = ListCompaniesUseCase::new(FakeParty::new());

        let result = usecase.handle(&anonymous(), request()).await;

        assert!(matches!(result, Err(UseCaseError::Unauthenticated)));
    }
}
