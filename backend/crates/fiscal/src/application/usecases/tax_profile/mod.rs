pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::customer_tax_profile_repository::CustomerTaxProfileRepository;
use crate::enterprise::entities::customer_tax_profile::{CustomerTaxProfile, SYSTEM_PROFILES};

const NAME_IN_USE: &str = "Já existe um perfil fiscal com este nome nesta companhia.";

fn tax_profile_json(profile: &CustomerTaxProfile) -> Value {
    json!({
        "id": profile.id(),
        "company_id": profile.company_id(),
        "name": profile.name(),
        "system_key": profile.system_key().map(|key| key.as_str()),
        "created_at": profile.created_at(),
        "deleted_at": profile.deleted_at(),
    })
}

pub async fn ensure_defaults(
    repository: &dyn CustomerTaxProfileRepository,
    actor: &Actor,
) -> Result<(), UseCaseError> {
    let existing = repository.system_keys(actor.company_id()).await?;
    let missing: Vec<CustomerTaxProfile> = SYSTEM_PROFILES
        .iter()
        .filter(|key| !existing.contains(key))
        .map(|key| CustomerTaxProfile::system(actor.company_id(), *key))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let actions: Vec<ActionPerformed> = missing
        .iter()
        .map(|profile| {
            ActionPerformed::new(
                actor,
                "fiscal.tax_profile.register",
                "tax_profile",
                profile.id(),
            )
            .after(tax_profile_json(profile))
        })
        .collect();
    repository.register_defaults(&missing, &actions).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::customer_tax_profile_repository::FakeCustomerTaxProfileRepository;
    use crate::application::usecases::fixtures::member;
    use crate::enterprise::value_objects::system_tax_profile::SystemTaxProfile;

    #[tokio::test]
    async fn creates_the_three_system_profiles_once_and_audits_each() {
        let company_id = Uuid::now_v7();
        let repository = Arc::new(FakeCustomerTaxProfileRepository::default());
        let actor = member(company_id, &["tax_profile:read"]);

        ensure_defaults(repository.as_ref(), &actor).await.unwrap();
        ensure_defaults(repository.as_ref(), &actor).await.unwrap();

        let keys: Vec<Option<SystemTaxProfile>> = repository
            .all()
            .iter()
            .map(CustomerTaxProfile::system_key)
            .collect();
        assert_eq!(
            keys,
            [
                Some(SystemTaxProfile::RuralProducer),
                Some(SystemTaxProfile::Taxpayer),
                Some(SystemTaxProfile::NonTaxpayer)
            ]
        );
        assert_eq!(repository.actions().len(), 3);
        assert_eq!(
            repository.actions()[0].action,
            "fiscal.tax_profile.register"
        );
    }
}
