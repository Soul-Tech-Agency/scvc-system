use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, CompanyAssistantDisabled, EventEnvelope};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::company::Company;

pub struct UpdateCompanyAssistantRequest {
    pub enabled: bool,
}

pub struct UpdateCompanyAssistantResponse {
    pub data: Company,
}

pub struct UpdateCompanyAssistantUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl UpdateCompanyAssistantUseCase {
    pub fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCompanyAssistantRequest,
    ) -> Result<UpdateCompanyAssistantResponse, UseCaseError> {
        actor.require_owner()?;

        let mut company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        let was_enabled = company.assistant_enabled();
        if was_enabled == request.enabled {
            return Ok(UpdateCompanyAssistantResponse { data: company });
        }

        company.set_assistant_enabled(request.enabled);

        let action = ActionPerformed::new(
            actor,
            "party.company.update_assistant",
            "company",
            company.id(),
        )
        .before(json!({ "assistant_enabled": was_enabled }))
        .after(json!({ "assistant_enabled": request.enabled }));
        let events = if request.enabled {
            Vec::new()
        } else {
            vec![EventEnvelope::new(
                actor,
                &CompanyAssistantDisabled {
                    company_id: company.id(),
                },
            )]
        };
        self.company_repository
            .save(&company, &action, &events)
            .await?;

        Ok(UpdateCompanyAssistantResponse { data: company })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{
        company_owned_by, decode, owner_of, restricted_in,
    };

    fn enabled(owner_id: Uuid) -> Company {
        let mut company = company_owned_by(owner_id);
        company.set_assistant_enabled(true);
        company
    }

    async fn set(
        repository: &Arc<FakeCompanyRepository>,
        actor: &Actor,
        enabled: bool,
    ) -> Result<UpdateCompanyAssistantResponse, UseCaseError> {
        UpdateCompanyAssistantUseCase::new(repository.clone())
            .handle(actor, UpdateCompanyAssistantRequest { enabled })
            .await
    }

    #[tokio::test]
    async fn the_owner_enables_the_assistant_without_publishing_an_event() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let updated = set(&repository, &owner_of(&company, owner_id), true)
            .await
            .unwrap()
            .data;

        assert!(updated.assistant_enabled());
        assert!(repository.stored(company.id()).unwrap().assistant_enabled());
        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.company.update_assistant");
        assert_eq!(action.entity, "company");
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(
            action.before,
            Some(serde_json::json!({ "assistant_enabled": false }))
        );
        assert_eq!(
            action.after,
            Some(serde_json::json!({ "assistant_enabled": true }))
        );
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn disabling_publishes_company_assistant_disabled() {
        let owner_id = Uuid::now_v7();
        let company = enabled(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let updated = set(&repository, &owner_of(&company, owner_id), false)
            .await
            .unwrap()
            .data;

        assert!(!updated.assistant_enabled());
        let events = repository.events();
        assert_eq!(events.len(), 1);
        assert_eq!(
            decode::<CompanyAssistantDisabled>(&events[0]),
            CompanyAssistantDisabled {
                company_id: company.id()
            }
        );
        assert_eq!(
            repository.actions()[0].after,
            Some(serde_json::json!({ "assistant_enabled": false }))
        );
    }

    #[tokio::test]
    async fn the_same_value_writes_nothing() {
        let owner_id = Uuid::now_v7();
        let disabled = company_owned_by(owner_id);
        let on = enabled(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            disabled.clone(),
            on.clone(),
        ]));

        let kept_off = set(&repository, &owner_of(&disabled, owner_id), false)
            .await
            .unwrap()
            .data;
        let kept_on = set(&repository, &owner_of(&on, owner_id), true)
            .await
            .unwrap()
            .data;

        assert!(!kept_off.assistant_enabled());
        assert!(kept_on.assistant_enabled());
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
        assert_eq!(repository.stored(on.id()), Some(on));
    }

    #[tokio::test]
    async fn a_restricted_member_is_forbidden_even_with_company_update() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["company:update"]);

        assert!(matches!(
            set(&repository, &actor, true).await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(repository.actions().is_empty());
        assert!(!repository.stored(company.id()).unwrap().assistant_enabled());
    }

    #[tokio::test]
    async fn an_integration_key_is_forbidden() {
        let company = enabled(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            company.id(),
            ["company:update".to_string()].into_iter().collect(),
        );

        assert!(matches!(
            set(&repository, &key, false).await,
            Err(UseCaseError::Forbidden(_))
        ));
        assert!(repository.actions().is_empty());
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn only_the_actors_company_changes() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let other = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![
            company.clone(),
            other.clone(),
        ]));

        set(&repository, &owner_of(&company, owner_id), true)
            .await
            .unwrap();

        assert!(repository.stored(company.id()).unwrap().assistant_enabled());
        assert_eq!(repository.stored(other.id()), Some(other));
    }

    #[tokio::test]
    async fn a_removed_company_is_not_found() {
        let owner_id = Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        company.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(matches!(
            set(&repository, &owner_of(&company, owner_id), true).await,
            Err(UseCaseError::NotFound("company"))
        ));
        assert!(repository.actions().is_empty());
    }
}
