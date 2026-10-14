use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{PERSONAL_FIELDS, company_json};
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::company::Company;

pub struct UpdateCompanyRequest {
    pub name: Option<String>,
}

pub struct UpdateCompanyResponse {
    pub data: Company,
}

pub struct UpdateCompanyUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl UpdateCompanyUseCase {
    pub fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCompanyRequest,
    ) -> Result<UpdateCompanyResponse, UseCaseError> {
        actor.require("company:update")?;

        let mut company = self
            .company_repository
            .find_by_id(actor.company_id())
            .await?
            .ok_or(UseCaseError::NotFound("company"))?;
        let before = company_json(&company);

        if let Some(name) = &request.name {
            company.rename(name)?;
        }

        let after = company_json(&company);
        if before == after {
            return Ok(UpdateCompanyResponse { data: company });
        }

        let action = ActionPerformed::new(actor, "party.company.update", "company", company.id())
            .before(before)
            .after(after)
            .personal_fields(PERSONAL_FIELDS);
        self.company_repository.save(&company, &action, &[]).await?;

        Ok(UpdateCompanyResponse { data: company })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::company_repository::FakeCompanyRepository;
    use crate::application::usecases::fixtures::{company_owned_by, owner_of, restricted_in};

    fn request(name: &str) -> UpdateCompanyRequest {
        UpdateCompanyRequest {
            name: Some(name.to_string()),
        }
    }

    #[tokio::test]
    async fn a_member_with_company_update_renames_the_company() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["company:update"]);

        let updated = UpdateCompanyUseCase::new(repository.clone())
            .handle(&actor, request("Cerealista Nova Safra"))
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Cerealista Nova Safra");
        assert_eq!(updated.document(), company.document());
        let action = &repository.actions()[0];
        assert_eq!(action.action, "party.company.update");
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(
            action.before.as_ref().unwrap()["name"],
            "Cerealista Boa Safra"
        );
        assert_eq!(
            action.after.as_ref().unwrap()["name"],
            "Cerealista Nova Safra"
        );
    }

    #[tokio::test]
    async fn the_owner_renames_the_company() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(
            UpdateCompanyUseCase::new(repository)
                .handle(&owner_of(&company, owner_id), request("Nova"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn requires_company_update() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let actor = restricted_in(&company, Uuid::now_v7(), &["partner:read"]);

        assert!(matches!(
            UpdateCompanyUseCase::new(repository.clone())
                .handle(&actor, request("Nova"))
                .await,
            Err(UseCaseError::Forbidden("company:update"))
        ));
        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn the_same_name_writes_nothing() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        UpdateCompanyUseCase::new(repository.clone())
            .handle(&owner_of(&company, owner_id), request(company.name()))
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn rejects_an_empty_name_and_writes_nothing() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(matches!(
            UpdateCompanyUseCase::new(repository.clone())
                .handle(&owner_of(&company, owner_id), request("   "))
                .await,
            Err(UseCaseError::Domain(shared_kernel::DomainError::Invalid {
                field: "name",
                ..
            }))
        ));
        assert!(repository.actions().is_empty());
        assert_eq!(repository.stored(company.id()), Some(company));
    }

    #[tokio::test]
    async fn an_update_without_a_name_writes_nothing() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        UpdateCompanyUseCase::new(repository.clone())
            .handle(
                &owner_of(&company, owner_id),
                UpdateCompanyRequest { name: None },
            )
            .await
            .unwrap();

        assert!(repository.actions().is_empty());
    }

    #[tokio::test]
    async fn a_removed_company_is_not_found() {
        let owner_id = Uuid::now_v7();
        let mut company = company_owned_by(owner_id);
        company.remove();
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        assert!(matches!(
            UpdateCompanyUseCase::new(repository)
                .handle(&owner_of(&company, owner_id), request("Nova"))
                .await,
            Err(UseCaseError::NotFound("company"))
        ));
    }

    #[tokio::test]
    async fn an_integration_key_with_company_update_renames_the_company() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            company.id(),
            ["company:update".to_string()].into_iter().collect(),
        );

        UpdateCompanyUseCase::new(repository.clone())
            .handle(&key, request("Nova"))
            .await
            .unwrap();

        assert_eq!(repository.stored(company.id()).unwrap().name(), "Nova");
        assert!(repository.events().is_empty());
    }

    #[tokio::test]
    async fn the_document_and_the_kind_stay_and_the_members_are_kept() {
        let owner_id = Uuid::now_v7();
        let company = company_owned_by(owner_id);
        let repository = Arc::new(FakeCompanyRepository::with(vec![company.clone()]));

        let updated = UpdateCompanyUseCase::new(repository)
            .handle(&owner_of(&company, owner_id), request("Nova"))
            .await
            .unwrap()
            .data;

        assert_eq!(updated.document(), company.document());
        assert_eq!(updated.kind(), company.kind());
        assert_eq!(updated.members(), company.members());
    }
}
