use std::sync::Arc;

use shared_kernel::{Caller, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::company::Company;

pub struct ListCompaniesRequest {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

pub struct ListCompaniesResponse {
    pub data: Vec<Company>,
    pub meta: PageMeta,
}

pub struct ListCompaniesUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl ListCompaniesUseCase {
    pub fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: ListCompaniesRequest,
    ) -> Result<ListCompaniesResponse, UseCaseError> {
        let user_id = caller.require_user()?;
        let page = PageRequest::new(request.page, request.per_page)?;

        let companies = self
            .company_repository
            .list_by_member(user_id, &page)
            .await?;

        Ok(ListCompaniesResponse {
            data: companies.items,
            meta: PageMeta::new(&page, companies.total),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use shared_kernel::DomainError;
    use shared_kernel::value_objects::{CompanyKind, Document};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{anonymous, company_owned_by, user_caller};
    use crate::enterprise::value_objects::member::role::Role;

    fn request(page: u32, per_page: u32) -> ListCompaniesRequest {
        ListCompaniesRequest {
            page: Some(page),
            per_page: Some(per_page),
        }
    }

    fn farm_owned_by(user_id: Uuid, document: &str) -> Company {
        Company::new(
            "Fazenda",
            Document::new(document).unwrap(),
            CompanyKind::Farm,
            user_id,
        )
        .unwrap()
    }

    #[tokio::test]
    async fn lists_only_the_active_companies_the_user_is_a_member_of() {
        let user_id = Uuid::now_v7();
        let owned = company_owned_by(user_id);
        let mut joined = farm_owned_by(Uuid::now_v7(), "11444777000161");
        joined
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap();
        let mut left = farm_owned_by(Uuid::now_v7(), "52998224725");
        let membership = left
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap()
            .id();
        left.remove_member(membership).unwrap();
        let mut removed = farm_owned_by(user_id, "11144477735");
        removed.remove();
        let other = farm_owned_by(Uuid::now_v7(), "12345678909");
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            owned.clone(),
            joined.clone(),
            left,
            removed,
            other,
        ]));

        let response = ListCompaniesUseCase::new(repository)
            .handle(&user_caller(user_id), request(1, 20))
            .await
            .unwrap();

        let ids: Vec<Uuid> = response.data.iter().map(Company::id).collect();
        assert_eq!(ids, [joined.id(), owned.id()]);
        assert_eq!(response.meta.total, 2);
    }

    #[tokio::test]
    async fn paginates() {
        let user_id = Uuid::now_v7();
        let first = company_owned_by(user_id);
        let second = farm_owned_by(user_id, "11444777000161");
        let repository = Arc::new(FakeCompanyRepository::with(vec![first.clone(), second]));

        let response = ListCompaniesUseCase::new(repository)
            .handle(&user_caller(user_id), request(2, 1))
            .await
            .unwrap();

        assert_eq!(response.data, [first]);
        assert_eq!(
            response.meta,
            PageMeta {
                page: 2,
                per_page: 1,
                total: 2
            }
        );
    }

    #[tokio::test]
    async fn rejects_an_invalid_page_size() {
        let repository = Arc::new(FakeCompanyRepository::default());

        assert!(matches!(
            ListCompaniesUseCase::new(repository)
                .handle(&user_caller(Uuid::now_v7()), request(1, 101))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "per_page",
                ..
            }))
        ));
    }

    #[tokio::test]
    async fn rejects_an_anonymous_caller() {
        let repository = Arc::new(FakeCompanyRepository::default());

        assert!(matches!(
            ListCompaniesUseCase::new(repository)
                .handle(&anonymous(), request(1, 20))
                .await,
            Err(UseCaseError::Unauthenticated)
        ));
    }

    #[tokio::test]
    async fn rejects_page_zero_and_per_page_zero() {
        let repository = Arc::new(FakeCompanyRepository::default());
        let usecase = ListCompaniesUseCase::new(repository);
        let caller = user_caller(Uuid::now_v7());

        for (page, per_page, field) in [(0, 20, "page"), (1, 0, "per_page")] {
            match usecase.handle(&caller, request(page, per_page)).await {
                Err(UseCaseError::Domain(DomainError::Invalid { field: found, .. })) => {
                    assert_eq!(found, field)
                }
                other => panic!("expected invalid {field}, got {:?}", other.err()),
            }
        }
    }

    #[tokio::test]
    async fn accepts_one_hundred_per_page() {
        let user_id = Uuid::now_v7();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company_owned_by(user_id)]));

        let response = ListCompaniesUseCase::new(repository)
            .handle(&user_caller(user_id), request(1, 100))
            .await
            .unwrap();

        assert_eq!(response.data.len(), 1);
        assert_eq!(response.meta.per_page, 100);
    }

    #[tokio::test]
    async fn an_integration_key_cannot_list_companies() {
        let repository = Arc::new(FakeCompanyRepository::default());
        let key = shared_kernel::Caller::new(
            None,
            shared_kernel::CallerKind::Integration(Uuid::now_v7()),
        );

        assert!(matches!(
            ListCompaniesUseCase::new(repository)
                .handle(&key, request(1, 20))
                .await,
            Err(UseCaseError::Forbidden("user"))
        ));
    }
}
