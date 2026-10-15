use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{NAME_IN_USE, tax_profile_json};
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::usecases::conflict;
use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;

pub struct UpdateTaxProfileRequest {
    pub id: Uuid,
    pub name: Option<String>,
}

pub struct UpdateTaxProfileResponse {
    pub data: CustomerTaxProfile,
}

pub struct UpdateTaxProfileUseCase {
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
}

impl UpdateTaxProfileUseCase {
    pub fn new(tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>) -> Self {
        Self {
            tax_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTaxProfileRequest,
    ) -> Result<UpdateTaxProfileResponse, UseCaseError> {
        actor.require("tax_profile:update")?;

        let mut profile = self
            .tax_profile_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("tax_profile"))?;
        let Some(name) = request.name else {
            return Ok(UpdateTaxProfileResponse { data: profile });
        };
        let before = tax_profile_json(&profile);
        let previous = profile.name().to_string();
        profile.rename(&name)?;
        if profile.name() == previous {
            return Ok(UpdateTaxProfileResponse { data: profile });
        }
        if self
            .tax_profile_repository
            .name_taken(actor.company_id(), profile.name(), Some(profile.id()))
            .await?
        {
            return Err(conflict("tax_profile_name_in_use", NAME_IN_USE));
        }

        let action = ActionPerformed::new(
            actor,
            "fiscal.tax_profile.update",
            "tax_profile",
            profile.id(),
        )
        .before(before)
        .after(tax_profile_json(&profile));
        self.tax_profile_repository.save(&profile, &action).await?;

        Ok(UpdateTaxProfileResponse { data: profile })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::usecases::fixtures::{member, tax_profile};
    use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["tax_profile:update"])
    }

    fn rename(id: Uuid, name: &str) -> UpdateTaxProfileRequest {
        UpdateTaxProfileRequest {
            id,
            name: Some(name.to_string()),
        }
    }

    #[tokio::test]
    async fn a_system_profile_can_be_renamed_and_keeps_its_key() {
        let company_id = Uuid::now_v7();
        let system = CustomerTaxProfile::system(company_id, SystemTaxProfile::RuralProducer);
        let repository = Arc::new(FakeCustomerTaxProfileRepository::with(vec![system.clone()]));

        let renamed = UpdateTaxProfileUseCase::new(repository.clone())
            .handle(&actor(company_id), rename(system.id(), "Produtor rural PF"))
            .await
            .unwrap()
            .data;

        assert_eq!(renamed.name(), "Produtor rural PF");
        assert_eq!(renamed.system_key(), Some(SystemTaxProfile::RuralProducer));
        assert_eq!(repository.actions()[0].action, "fiscal.tax_profile.update");
    }

    #[tokio::test]
    async fn refuses_the_name_of_another_profile() {
        let company_id = Uuid::now_v7();
        let first = tax_profile(company_id, "Cooperativa");
        let second = tax_profile(company_id, "Exportadora");
        let repository = Arc::new(FakeCustomerTaxProfileRepository::with(vec![
            first.clone(),
            second.clone(),
        ]));

        assert!(matches!(
            UpdateTaxProfileUseCase::new(repository)
                .handle(&actor(company_id), rename(second.id(), "Cooperativa"))
                .await,
            Err(UseCaseError::Conflict {
                code: "tax_profile_name_in_use",
                ..
            })
        ));
    }

    #[tokio::test]
    async fn the_same_name_writes_nothing() {
        let company_id = Uuid::now_v7();
        let stored = tax_profile(company_id, "Cooperativa");
        let repository = Arc::new(FakeCustomerTaxProfileRepository::with(vec![stored.clone()]));

        UpdateTaxProfileUseCase::new(repository.clone())
            .handle(&actor(company_id), rename(stored.id(), " Cooperativa "))
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn another_company_or_a_member_without_update_cannot() {
        let company_id = Uuid::now_v7();
        let stored = tax_profile(company_id, "Cooperativa");
        let usecase =
            UpdateTaxProfileUseCase::new(Arc::new(FakeCustomerTaxProfileRepository::with(vec![
                stored.clone(),
            ])));

        assert!(matches!(
            usecase
                .handle(&actor(Uuid::now_v7()), rename(stored.id(), "Outro"))
                .await,
            Err(UseCaseError::NotFound("tax_profile"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["tax_profile:read"]),
                    rename(stored.id(), "Outro")
                )
                .await,
            Err(UseCaseError::Forbidden("tax_profile:update"))
        ));
    }
}
