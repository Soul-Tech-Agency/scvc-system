use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{NAME_IN_USE, ensure_defaults, tax_profile_json};
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;

pub struct RegisterTaxProfileRequest {
    pub name: String,
}

pub struct RegisterTaxProfileResponse {
    pub data: CustomerTaxProfile,
}

pub struct RegisterTaxProfileUseCase {
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
}

impl RegisterTaxProfileUseCase {
    pub fn new(tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>) -> Self {
        Self {
            tax_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTaxProfileRequest,
    ) -> Result<RegisterTaxProfileResponse, UseCaseError> {
        actor.require("tax_profile:create")?;
        let profile = CustomerTaxProfile::new(actor.company_id(), &request.name)?;
        ensure_defaults(self.tax_profile_repository.as_ref(), actor).await?;

        if self
            .tax_profile_repository
            .name_taken(actor.company_id(), profile.name(), None)
            .await?
        {
            return Err(conflict("tax_profile_name_in_use", NAME_IN_USE));
        }
        let action = ActionPerformed::new(
            actor,
            "fiscal.tax_profile.register",
            "tax_profile",
            profile.id(),
        )
        .after(tax_profile_json(&profile));
        self.tax_profile_repository
            .register(&profile, &action)
            .await?;

        Ok(RegisterTaxProfileResponse { data: profile })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::usecases::fixtures::member;

    fn request(name: &str) -> RegisterTaxProfileRequest {
        RegisterTaxProfileRequest {
            name: name.to_string(),
        }
    }

    #[tokio::test]
    async fn adds_a_kind_of_customer_without_a_system_key() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCustomerTaxProfileRepository::default());

        let profile = RegisterTaxProfileUseCase::new(repository.clone())
            .handle(
                &member(company_id, &["tax_profile:create"]),
                request("Cooperativa"),
            )
            .await
            .unwrap()
            .data;

        assert_eq!(profile.name(), "Cooperativa");
        assert_eq!(profile.system_key(), None);
        assert_eq!(repository.all().len(), 4);
        assert_eq!(repository.actions().last().unwrap().entity_id, profile.id());
    }

    #[tokio::test]
    async fn refuses_the_name_of_another_profile_including_a_system_one() {
        let company_id = Uuid::now_v7();
        let usecase =
            RegisterTaxProfileUseCase::new(Arc::new(FakeCustomerTaxProfileRepository::default()));
        let actor = member(company_id, &["tax_profile:create"]);

        assert!(matches!(
            usecase.handle(&actor, request("Produtor rural")).await,
            Err(UseCaseError::Conflict {
                code: "tax_profile_name_in_use",
                ..
            })
        ));
        assert!(usecase.handle(&actor, request("Cooperativa")).await.is_ok());
        assert!(
            usecase
                .handle(&actor, request("Cooperativa"))
                .await
                .is_err()
        );
        assert!(
            usecase
                .handle(
                    &member(Uuid::now_v7(), &["tax_profile:create"]),
                    request("Cooperativa")
                )
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn refuses_a_blank_name_and_a_member_without_create() {
        let usecase =
            RegisterTaxProfileUseCase::new(Arc::new(FakeCustomerTaxProfileRepository::default()));
        let company_id = Uuid::now_v7();

        assert!(matches!(
            usecase
                .handle(&member(company_id, &["tax_profile:create"]), request(" "))
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "name",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["tax_profile:read"]),
                    request("Cooperativa")
                )
                .await,
            Err(UseCaseError::Forbidden("tax_profile:create"))
        ));
    }
}
