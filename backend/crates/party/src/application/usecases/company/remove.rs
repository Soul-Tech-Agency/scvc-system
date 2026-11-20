use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::{ActionPerformed, CompanyRemoved, EventEnvelope};
use shared_kernel::{Actor, UseCaseError};

use super::{PERSONAL_FIELDS, snapshot};
use crate::application::repositories::CompanyRepository;
use crate::enterprise::entities::Company;

pub(crate) struct RemoveCompanyRequest;

pub(crate) struct RemoveCompanyResponse {
    pub(crate) data: Company,
}

pub(crate) struct RemoveCompanyUseCase {
    company_repository: Arc<dyn CompanyRepository>,
}

impl RemoveCompanyUseCase {
    pub(crate) fn new(company_repository: Arc<dyn CompanyRepository>) -> Self {
        Self { company_repository }
    }

    pub(crate) async fn handle(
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
        let before = snapshot(&company);
        company.remove(Utc::now());

        let action = ActionPerformed::new(actor, "party.company.remove", "company", company.id())
            .before(before)
            .after(snapshot(&company))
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
    use crate::application::repositories::fakes::FakeParty;
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::enterprise::entities::company::tests::company;

    #[tokio::test]
    async fn an_owner_removes_the_company() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let company = company(user_id);
        fake.add_company(company.clone());
        let usecase = RemoveCompanyUseCase::new(fake.clone());

        let removed = usecase
            .handle(&owner(company.id(), user_id), RemoveCompanyRequest)
            .await
            .unwrap()
            .data;

        assert!(removed.deleted_at().is_some());
        let stored = fake.company(company.id()).unwrap();
        assert!(stored.deleted_at().is_some());
        assert!(stored.is_owner(user_id));
    }

    #[tokio::test]
    async fn publishes_company_removed() {
        let fake = FakeParty::new();
        let user_id = Uuid::now_v7();
        let company = company(user_id);
        fake.add_company(company.clone());
        let usecase = RemoveCompanyUseCase::new(fake.clone());

        usecase
            .handle(&owner(company.id(), user_id), RemoveCompanyRequest)
            .await
            .unwrap();

        assert_eq!(
            fake.events()[0]
                .decode::<CompanyRemoved>()
                .unwrap()
                .company_id,
            company.id()
        );
        assert_eq!(fake.actions()[0].action, "party.company.remove");
    }

    #[tokio::test]
    async fn only_an_owner_can_remove_it() {
        let fake = FakeParty::new();
        let company = company(Uuid::now_v7());
        fake.add_company(company.clone());
        let usecase = RemoveCompanyUseCase::new(fake.clone());

        let result = usecase
            .handle(
                &restricted(company.id(), Uuid::now_v7(), crate::PERMISSIONS),
                RemoveCompanyRequest,
            )
            .await;

        assert!(is_forbidden(&result));
        assert!(fake.company(company.id()).unwrap().deleted_at().is_none());
    }

    #[tokio::test]
    async fn records_the_removal_with_the_document_as_personal_data() {
        let fake = FakeParty::new();
        let owner_id = Uuid::now_v7();
        let company = company(owner_id);
        fake.add_company(company.clone());
        let usecase = RemoveCompanyUseCase::new(fake.clone());

        usecase
            .handle(&owner(company.id(), owner_id), RemoveCompanyRequest)
            .await
            .unwrap();

        let action = &fake.actions()[0];
        assert_eq!(action.action, "party.company.remove");
        assert_eq!(action.entity_id, company.id());
        assert_eq!(action.company_id, Some(company.id()));
        assert_eq!(action.personal_fields, vec!["/document"]);
        assert!(action.before.as_ref().unwrap()["deleted_at"].is_null());
        assert!(!action.after.as_ref().unwrap()["deleted_at"].is_null());
    }

    #[tokio::test]
    async fn an_integration_key_cannot_remove_it() {
        let fake = FakeParty::new();
        let company = company(Uuid::now_v7());
        fake.add_company(company.clone());
        let usecase = RemoveCompanyUseCase::new(fake.clone());
        let key = shared_kernel::Actor::integration(
            None,
            Uuid::now_v7(),
            company.id(),
            crate::PERMISSIONS.iter().map(|p| p.to_string()).collect(),
        );

        let result = usecase.handle(&key, RemoveCompanyRequest).await;

        assert!(is_forbidden(&result));
        assert!(fake.events().is_empty());
    }
}
