use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::company_logo_repository::CompanyLogoRepository;
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::company::Company;
use crate::enterprise::entities::company_logo::CompanyLogo;

pub struct GetCompanyRequest;

pub struct GetCompanyResponse {
    pub data: Company,
    pub logo: Option<CompanyLogo>,
}

pub struct GetCompanyUseCase {
    company_repository: Arc<dyn CompanyRepository>,
    company_logo_repository: Arc<dyn CompanyLogoRepository>,
}

impl GetCompanyUseCase {
    pub fn new(
        company_repository: Arc<dyn CompanyRepository>,
        company_logo_repository: Arc<dyn CompanyLogoRepository>,
    ) -> Self {
        Self {
            company_repository,
            company_logo_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetCompanyRequest,
    ) -> Result<GetCompanyResponse, UseCaseError> {
        let company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        let logo = self
            .company_logo_repository
            .find_many(&[company.id()])
            .await?
            .pop();

        Ok(GetCompanyResponse {
            data: company,
            logo,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::company_logo_repository::FakeCompanyLogoRepository;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::logo_of;
    use crate::application::usecases::fixtures::{company_owned_by, no_logos, restricted_in};

    #[tokio::test]
    async fn any_member_gets_the_active_company() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let actor = restricted_in(&company, uuid::Uuid::now_v7(), &[]);

        let response = GetCompanyUseCase::new(repository, no_logos())
            .handle(&actor, GetCompanyRequest)
            .await
            .unwrap();

        assert_eq!(response.data, company);
        assert!(response.logo.is_none());
    }

    #[tokio::test]
    async fn the_company_comes_with_its_logo_and_never_another_companys() {
        let company = company_owned_by(uuid::Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let logo = logo_of(company.id());
        let logos = Arc::new(FakeCompanyLogoRepository::with(vec![
            logo_of(uuid::Uuid::now_v7()),
            logo.clone(),
        ]));
        let actor = restricted_in(&company, uuid::Uuid::now_v7(), &[]);

        let response = GetCompanyUseCase::new(repository, logos)
            .handle(&actor, GetCompanyRequest)
            .await
            .unwrap();

        assert_eq!(response.logo, Some(logo));
    }

    #[tokio::test]
    async fn ac5_any_member_gets_the_scheduled_purge_with_the_company() {
        let owner_id = uuid::Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        let request_id = company
            .request_purge(owner_id, shared_kernel::value_objects::Channel::Email)
            .unwrap()
            .id();
        company
            .confirm_purge(request_id, owner_id, chrono::Utc::now())
            .unwrap();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let actor = restricted_in(&company, uuid::Uuid::now_v7(), &[]);

        let response = GetCompanyUseCase::new(repository, no_logos())
            .handle(&actor, GetCompanyRequest)
            .await
            .unwrap();

        let purge = response.data.purge_request().unwrap();
        assert_eq!(purge.requested_by(), owner_id);
        assert_eq!(
            purge.purge_at(),
            company.purge_request().unwrap().purge_at()
        );
    }

    #[tokio::test]
    async fn a_removed_company_is_not_found() {
        let mut company = company_owned_by(uuid::Uuid::now_v7());
        company.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let actor = restricted_in(&company, uuid::Uuid::now_v7(), &[]);

        assert!(matches!(
            GetCompanyUseCase::new(repository, no_logos())
                .handle(&actor, GetCompanyRequest)
                .await,
            Err(UseCaseError::NotFound("company"))
        ));
    }
}
