use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::ensure_defaults;
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;

pub struct GetTaxProfileRequest {
    pub id: Uuid,
}

pub struct GetTaxProfileResponse {
    pub data: CustomerTaxProfile,
}

pub struct GetTaxProfileUseCase {
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
}

impl GetTaxProfileUseCase {
    pub fn new(tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>) -> Self {
        Self {
            tax_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTaxProfileRequest,
    ) -> Result<GetTaxProfileResponse, UseCaseError> {
        actor.require("tax_profile:read")?;
        ensure_defaults(self.tax_profile_repository.as_ref(), actor).await?;

        let profile = self
            .tax_profile_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("tax_profile"))?;

        Ok(GetTaxProfileResponse { data: profile })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::usecases::fixtures::{member, tax_profile};

    #[tokio::test]
    async fn gives_a_profile_of_the_company_not_removed() {
        let company_id = Uuid::now_v7();
        let stored = tax_profile(company_id, "Cooperativa");
        let mut removed = tax_profile(company_id, "Antigo");
        removed.remove().unwrap();
        let usecase =
            GetTaxProfileUseCase::new(Arc::new(FakeCustomerTaxProfileRepository::with(vec![
                stored.clone(),
                removed.clone(),
            ])));
        let actor = member(company_id, &["tax_profile:read"]);

        let found = usecase
            .handle(&actor, GetTaxProfileRequest { id: stored.id() })
            .await
            .unwrap()
            .data;

        assert_eq!(found, stored);
        assert!(matches!(
            usecase
                .handle(&actor, GetTaxProfileRequest { id: removed.id() })
                .await,
            Err(UseCaseError::NotFound("tax_profile"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &["tax_profile:read"]),
                    GetTaxProfileRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::NotFound("tax_profile"))
        ));
    }

    #[tokio::test]
    async fn requires_tax_profile_read() {
        let usecase =
            GetTaxProfileUseCase::new(Arc::new(FakeCustomerTaxProfileRepository::default()));

        assert!(matches!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &["tax_rule:read"]),
                    GetTaxProfileRequest { id: Uuid::now_v7() }
                )
                .await,
            Err(UseCaseError::Forbidden("tax_profile:read"))
        ));
    }
}
