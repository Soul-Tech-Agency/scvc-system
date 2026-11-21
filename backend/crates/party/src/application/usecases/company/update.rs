use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};

use super::{PERSONAL_FIELDS, snapshot};
use crate::application::repositories::CompanyRepository;
use crate::enterprise::entities::Company;

pub(crate) struct UpdateCompanyRequest {
    pub(crate) name: Option<String>,
}

pub(crate) struct UpdateCompanyResponse {
    pub(crate) data: Company,
}

pub(crate) struct UpdateCompanyUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl UpdateCompanyUseCase {
    pub(crate) fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub(crate) async fn handle(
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
        let before = company.clone();

        if let Some(name) = request.name {
            company.rename(&name)?;
        }
        if company == before {
            return Ok(UpdateCompanyResponse { data: company });
        }

        let action = ActionPerformed::new(actor, "party.company.update", "company", company.id())
            .before(snapshot(&before))
            .after(snapshot(&company))
            .personal_fields(PERSONAL_FIELDS);
        self.company_repository.save(&company, &action, &[]).await?;

        Ok(UpdateCompanyResponse { data: company })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::enterprise::entities::company::tests::company;

    fn rename() -> UpdateCompanyRequest {
        UpdateCompanyRequest {
            name: Some("Fazenda Nova".into()),
        }
    }

    #[tokio::test]
    async fn an_owner_renames_the_company() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let company = company(user_id);
        fake.add_company(company.clone());
        let usecase = UpdateCompanyUseCase::new(fake.clone());

        let updated = usecase
            .handle(&owner(company.id(), user_id), rename())
            .await
            .unwrap()
            .data;

        assert_eq!(updated.name(), "Fazenda Nova");
        assert_eq!(fake.company(company.id()).unwrap().name(), "Fazenda Nova");
        assert_eq!(fake.actions()[0].action, "party.company.update");
    }

    #[tokio::test]
    async fn a_member_with_company_update_renames_it() {
        let fake = FakeParty::new();
        let company = company(Uuid::now_v7());
        fake.add_company(company.clone());
        let usecase = UpdateCompanyUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &restricted(company.id(), Uuid::now_v7(), &["company:update"]),
                rename(),
            )
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn requires_company_update() {
        let fake = FakeParty::new();
        let company = company(Uuid::now_v7());
        fake.add_company(company.clone());
        let usecase = UpdateCompanyUseCase::new(fake.clone());

        let result = usecase
            .handle(&restricted(company.id(), Uuid::now_v7(), &[]), rename())
            .await;

        assert!(is_forbidden(&result));
        assert_eq!(fake.company(company.id()).unwrap().name(), company.name());
    }

    #[tokio::test]
    async fn changes_only_the_active_company() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let mine = company(user_id);
        let other = company(Uuid::now_v7());
        fake.add_company(mine.clone());
        fake.add_company(other.clone());
        let usecase = UpdateCompanyUseCase::new(fake.clone());

        usecase
            .handle(&owner(mine.id(), user_id), rename())
            .await
            .unwrap();

        assert_eq!(fake.company(other.id()).unwrap().name(), other.name());
    }
}
