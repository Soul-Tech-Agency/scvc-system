use std::sync::Arc;

use shared_kernel::value_objects::Document;
use shared_kernel::{Actor, UseCaseError};

use super::company_document;
use crate::application::ports::company_directory::CompanyDirectory;
use crate::application::repositories::traits::fiscal_profile_repository::{
    CounterLocks, FiscalProfileRepository,
};
use crate::enterprise::entities::fiscal_profile::FiscalProfile;

pub struct GetProfileRequest;

pub struct GetProfileResponse {
    pub data: FiscalProfile,
    pub document: Document,
    pub locks: CounterLocks,
}

pub struct GetProfileUseCase {
    profile_repository: Arc<dyn FiscalProfileRepository>,
    companies: Arc<dyn CompanyDirectory>,
}

impl GetProfileUseCase {
    pub fn new(
        profile_repository: Arc<dyn FiscalProfileRepository>,
        companies: Arc<dyn CompanyDirectory>,
    ) -> Self {
        Self {
            profile_repository,
            companies,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetProfileRequest,
    ) -> Result<GetProfileResponse, UseCaseError> {
        actor.require("fiscal_profile:read")?;

        let profile = self
            .profile_repository
            .find(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("fiscal_profile"))?;
        let document = company_document(self.companies.as_ref(), actor.company_id()).await?;

        Ok(GetProfileResponse {
            data: profile,
            document,
            locks: self
                .profile_repository
                .counter_locks(actor.company_id())
                .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::company_directory::FakeCompanyDirectory;
    use crate::application::repositories::fakes::fiscal_profile_repository::FakeFiscalProfileRepository;
    use crate::application::usecases::fixtures::{COMPANY_CNPJ, member, owner, ready_profile};

    fn usecase(company_id: Uuid) -> GetProfileUseCase {
        GetProfileUseCase::new(
            Arc::new(FakeFiscalProfileRepository::with(vec![ready_profile(
                company_id,
            )])),
            Arc::new(FakeCompanyDirectory::default().with(company_id, COMPANY_CNPJ)),
        )
    }

    #[tokio::test]
    async fn gives_the_owner_the_profile_with_the_companys_document() {
        let company_id = Uuid::now_v7();

        let response = usecase(company_id)
            .handle(&owner(company_id), GetProfileRequest)
            .await
            .unwrap();

        assert_eq!(response.data.company_id(), company_id);
        assert_eq!(response.document.as_str(), COMPANY_CNPJ);
    }

    #[tokio::test]
    async fn a_company_without_a_profile_is_not_found() {
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase(Uuid::now_v7())
                .handle(&owner(company_id), GetProfileRequest)
                .await,
            Err(UseCaseError::NotFound("fiscal_profile"))
        ));
    }

    #[tokio::test]
    async fn a_member_reads_it_only_with_its_permission() {
        let company_id = Uuid::now_v7();

        assert!(
            usecase(company_id)
                .handle(
                    &member(company_id, &["fiscal_profile:read"]),
                    GetProfileRequest
                )
                .await
                .is_ok()
        );

        assert!(matches!(
            usecase(company_id)
                .handle(
                    &member(company_id, &["invoice:read", "tax_rule:read"]),
                    GetProfileRequest
                )
                .await,
            Err(UseCaseError::Forbidden("fiscal_profile:read"))
        ));
    }
}
