use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::tax_profile_json;
use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::application::usecases::rule;
use crate::enterprise::entities::customer_tax_profile::CustomerTaxProfile;

pub const IN_USE: &str =
    "Este perfil é usado por uma regra fiscal ou por um parceiro e não pode ser removido.";

pub struct RemoveTaxProfileRequest {
    pub id: Uuid,
}

pub struct RemoveTaxProfileResponse {
    pub data: CustomerTaxProfile,
}

pub struct RemoveTaxProfileUseCase {
    tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>,
}

impl RemoveTaxProfileUseCase {
    pub fn new(tax_profile_repository: Arc<dyn CustomerTaxProfileRepository>) -> Self {
        Self {
            tax_profile_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTaxProfileRequest,
    ) -> Result<RemoveTaxProfileResponse, UseCaseError> {
        actor.require("tax_profile:delete")?;

        let mut profile = self
            .tax_profile_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("tax_profile"))?;
        let before = tax_profile_json(&profile);
        profile.remove()?;
        if self
            .tax_profile_repository
            .in_use(actor.company_id(), profile.id())
            .await?
        {
            return Err(rule("tax_profile_in_use", IN_USE));
        }

        let action = ActionPerformed::new(
            actor,
            "fiscal.tax_profile.remove",
            "tax_profile",
            profile.id(),
        )
        .before(before)
        .after(tax_profile_json(&profile));
        self.tax_profile_repository.save(&profile, &action).await?;

        Ok(RemoveTaxProfileResponse { data: profile })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::usecases::fixtures::{member, tax_profile};
    use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;

    fn actor(company_id: Uuid) -> Actor {
        member(company_id, &["tax_profile:delete"])
    }

    #[tokio::test]
    async fn removes_a_profile_nobody_uses() {
        let company_id = Uuid::now_v7();
        let stored = tax_profile(company_id, "Cooperativa");
        let repository = Arc::new(FakeCustomerTaxProfileRepository::with(vec![stored.clone()]));

        let removed = RemoveTaxProfileUseCase::new(repository.clone())
            .handle(
                &actor(company_id),
                RemoveTaxProfileRequest { id: stored.id() },
            )
            .await
            .unwrap()
            .data;

        assert!(removed.is_removed());
        assert!(repository.stored(stored.id()).unwrap().is_removed());
        assert_eq!(repository.actions()[0].action, "fiscal.tax_profile.remove");
    }

    #[tokio::test]
    async fn a_profile_used_by_a_rule_or_a_partner_is_in_use() {
        let company_id = Uuid::now_v7();
        let stored = tax_profile(company_id, "Cooperativa");
        let repository = Arc::new(
            FakeCustomerTaxProfileRepository::with(vec![stored.clone()]).used_by(stored.id()),
        );

        assert!(matches!(
            RemoveTaxProfileUseCase::new(repository.clone())
                .handle(
                    &actor(company_id),
                    RemoveTaxProfileRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "tax_profile_in_use",
                ..
            }))
        ));
        assert!(!repository.stored(stored.id()).unwrap().is_removed());
    }

    #[tokio::test]
    async fn a_system_profile_is_never_removed() {
        let company_id = Uuid::now_v7();
        let system = CustomerTaxProfile::system(company_id, SystemTaxProfile::NonTaxpayer);
        let repository = Arc::new(FakeCustomerTaxProfileRepository::with(vec![system.clone()]));

        assert!(matches!(
            RemoveTaxProfileUseCase::new(repository.clone())
                .handle(
                    &actor(company_id),
                    RemoveTaxProfileRequest { id: system.id() }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "system_tax_profile",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn requires_tax_profile_delete_and_the_same_company() {
        let company_id = Uuid::now_v7();
        let stored = tax_profile(company_id, "Cooperativa");
        let usecase =
            RemoveTaxProfileUseCase::new(Arc::new(FakeCustomerTaxProfileRepository::with(vec![
                stored.clone(),
            ])));

        assert!(matches!(
            usecase
                .handle(
                    &member(company_id, &["tax_profile:update"]),
                    RemoveTaxProfileRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("tax_profile:delete"))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &actor(Uuid::now_v7()),
                    RemoveTaxProfileRequest { id: stored.id() }
                )
                .await,
            Err(UseCaseError::NotFound("tax_profile"))
        ));
    }
}
