use std::sync::Arc;

use shared_kernel::events::{ActionPerformed, CompanyRemoved, EventEnvelope};
use shared_kernel::{Actor, UseCaseError};

use super::{PERSONAL_FIELDS, company_json};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::company::Company;

pub struct RemoveCompanyRequest;

pub struct RemoveCompanyResponse {
    pub data: Company,
}

pub struct RemoveCompanyUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl RemoveCompanyUseCase {
    pub fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: RemoveCompanyRequest,
    ) -> Result<RemoveCompanyResponse, UseCaseError> {
        actor.require_owner()?;

        let mut company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        let before = company_json(&company);
        company.remove();

        let action = ActionPerformed::new(actor, "party.company.remove", "company", company.id())
            .before(before)
            .after(company_json(&company))
            .personal_fields(PERSONAL_FIELDS);
        let event = EventEnvelope::new(
            actor,
            &CompanyRemoved {
                company_id: company.id(),
            },
        );
        self.company_repository
            .save(&company, &action, &[event])
            .await?;

        Ok(RemoveCompanyResponse { data: company })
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

    #[tokio::test]
    async fn the_owner_removes_the_company_and_publishes_company_removed() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let removed = RemoveCompanyUseCase::new(repository.clone())
            .handle(&owner_of(&company, owner_id), RemoveCompanyRequest)
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        assert_eq!(removed.members(), company.members());
        assert_eq!(
            decode::<CompanyRemoved>(&repository.events()[0]),
            CompanyRemoved {
                company_id: company.id()
            }
        );
        assert_eq!(repository.actions()[0].action, "party.company.remove");
    }

    #[tokio::test]
    async fn only_the_owner_can_remove() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["company:update"]);

        assert!(matches!(
            RemoveCompanyUseCase::new(repository.clone())
                .handle(&actor, RemoveCompanyRequest)
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn a_removed_company_cannot_be_removed_again() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let usecase = RemoveCompanyUseCase::new(repository.clone());
        let actor = owner_of(&company, owner_id);
        usecase.handle(&actor, RemoveCompanyRequest).await.unwrap();

        assert!(matches!(
            usecase.handle(&actor, RemoveCompanyRequest).await,
            Err(UseCaseError::NotFound("company"))
        ));
        assert_eq!(repository.events().len(), 1);
    }

    #[tokio::test]
    async fn audits_before_and_after_with_the_company_document_as_personal() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        RemoveCompanyUseCase::new(repository.clone())
            .handle(&owner_of(&company, owner_id), RemoveCompanyRequest)
            .await
            .unwrap();

        let action = &repository.actions()[0];
        assert_eq!(action.actor, shared_kernel::CallerKind::User(owner_id));
        assert_eq!(action.company_id, Some(company.id()));
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["deleted_at"].is_null());
        assert_eq!(action.personal_fields, ["/document"]);
    }

    #[tokio::test]
    async fn an_integration_key_never_removes_the_company() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let key = shared_kernel::Actor::integration(
            None,
            Uuid::now_v7(),
            company.id(),
            ["company:update".to_string()].into_iter().collect(),
        );

        assert!(matches!(
            RemoveCompanyUseCase::new(repository.clone())
                .handle(&key, RemoveCompanyRequest)
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(
            repository
                .stored(company.id())
                .unwrap()
                .deleted_at()
                .is_none()
        );
    }

    #[tokio::test]
    async fn the_company_document_is_free_once_removed() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        RemoveCompanyUseCase::new(repository.clone())
            .handle(&owner_of(&company, owner_id), RemoveCompanyRequest)
            .await
            .unwrap();

        assert!(
            !crate::application::repositories::traits::company_repository::CompanyRepository::document_taken(
                repository.as_ref(),
                company.document()
            )
            .await
            .unwrap()
        );
    }
}
