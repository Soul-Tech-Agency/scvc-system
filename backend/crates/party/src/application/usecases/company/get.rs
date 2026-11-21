use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::CompanyRepository;
use crate::enterprise::entities::Company;

pub(crate) struct GetCompanyRequest;

pub(crate) struct GetCompanyResponse {
    pub(crate) data: Company,
}

pub(crate) struct GetCompanyUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl GetCompanyUseCase {
    pub(crate) fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        _request: GetCompanyRequest,
    ) -> Result<GetCompanyResponse, UseCaseError> {
        let company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;

        Ok(GetCompanyResponse { data: company })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_not_found, restricted};
    use crate::enterprise::entities::company::tests::company;

    #[tokio::test]
    async fn returns_the_active_company() {
        let fake = FakeParty::new();
        let company = company(Uuid::now_v7());
        fake.add_company(company.clone());
        let usecase = GetCompanyUseCase::new(fake);

        let found = usecase
            .handle(
                &restricted(company.id(), Uuid::now_v7(), &[]),
                GetCompanyRequest,
            )
            .await
            .unwrap();

        assert_eq!(found.data, company);
    }

    #[tokio::test]
    async fn a_removed_company_is_not_found() {
        let fake = FakeParty::new();
        let mut company = company(Uuid::now_v7());
        company.remove(chrono::Utc::now());
        fake.add_company(company.clone());
        let usecase = GetCompanyUseCase::new(fake);

        let result = usecase
            .handle(
                &restricted(company.id(), Uuid::now_v7(), &[]),
                GetCompanyRequest,
            )
            .await;

        assert!(is_not_found(&result));
    }
}
