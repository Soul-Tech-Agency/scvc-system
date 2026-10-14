use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::Document;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::paginate;
use crate::application::repositories::traits::company_repository::CompanyRepository;
use crate::enterprise::entities::company::{Company, CompanyRecord};

#[derive(Default)]
pub struct FakeCompanyRepository {
    companies: Mutex<Vec<Company>>,
    actions: Mutex<Vec<ActionPerformed>>,
    events: Mutex<Vec<EventEnvelope>>,
}

impl FakeCompanyRepository {
    pub fn with(companies: Vec<Company>) -> Self {
        Self {
            companies: Mutex::new(companies),
            ..Self::default()
        }
    }

    pub fn stored(&self, id: Uuid) -> Option<Company> {
        self.companies
            .lock()
            .unwrap()
            .iter()
            .find(|company| company.id() == id)
            .cloned()
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<EventEnvelope> {
        self.events.lock().unwrap().clone()
    }

    fn all(&self) -> Vec<Company> {
        self.companies.lock().unwrap().clone()
    }

    fn log(&self, action: &ActionPerformed, events: &[EventEnvelope]) {
        self.actions.lock().unwrap().push(action.clone());
        self.events.lock().unwrap().extend_from_slice(events);
    }
}

fn has_a_user_twice(company: &Company) -> bool {
    let mut seen = std::collections::HashSet::new();
    company
        .members()
        .iter()
        .filter(|member| member.is_active())
        .any(|member| !seen.insert(member.user_id()))
}

fn with_version(company: &Company, version: i64) -> Result<Company, RepositoryError> {
    Company::restore(CompanyRecord {
        id: company.id(),
        name: company.name().to_string(),
        document: company.document().clone(),
        kind: company.kind(),
        version,
        created_at: company.created_at(),
        deleted_at: company.deleted_at(),
        members: company.members().to_vec(),
    })
    .map_err(|error| RepositoryError::Unexpected(Box::new(error)))
}

#[async_trait]
impl CompanyRepository for FakeCompanyRepository {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<Company>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .find(|company| company.id() == id && company.deleted_at().is_none()))
    }

    async fn list_by_member(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Company>, RepositoryError> {
        let mut companies: Vec<Company> = self
            .all()
            .into_iter()
            .filter(|company| {
                company.deleted_at().is_none() && company.active_member_of(user_id).is_some()
            })
            .collect();
        companies.sort_by_key(|company| std::cmp::Reverse((company.created_at(), company.id())));
        Ok(paginate(companies, page))
    }

    async fn list_with_user(&self, user_id: Uuid) -> Result<Vec<Company>, RepositoryError> {
        Ok(self
            .all()
            .into_iter()
            .filter(|company| {
                company
                    .members()
                    .iter()
                    .any(|member| member.user_id() == user_id)
            })
            .collect())
    }

    async fn document_taken(&self, document: &Document) -> Result<bool, RepositoryError> {
        Ok(self
            .all()
            .iter()
            .any(|company| company.deleted_at().is_none() && company.document() == document))
    }

    async fn register(
        &self,
        company: &Company,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut companies = self.companies.lock().unwrap();
        let taken = companies.iter().any(|stored| {
            stored.id() == company.id()
                || (stored.deleted_at().is_none()
                    && company.deleted_at().is_none()
                    && stored.document() == company.document())
        });
        if taken || has_a_user_twice(company) {
            return Err(RepositoryError::Conflict("party.companies".to_string()));
        }
        companies.push(company.clone());
        drop(companies);
        self.log(action, &[]);
        Ok(())
    }

    async fn save(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut companies = self.companies.lock().unwrap();
        let Some(index) = companies.iter().position(|stored| {
            stored.id() == company.id() && stored.version() == company.version()
        }) else {
            return Err(RepositoryError::Conflict(
                "party.companies.version".to_string(),
            ));
        };
        if has_a_user_twice(company) {
            return Err(RepositoryError::Conflict(
                "party.members_company_user_key".to_string(),
            ));
        }
        companies[index] = with_version(company, company.version() + 1)?;
        drop(companies);
        self.log(action, events);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::application::usecases::fixtures::{anonymous, company_owned_by};
    use crate::enterprise::value_objects::member::role::Role;

    fn action(company: &Company) -> ActionPerformed {
        ActionPerformed::new(&anonymous(), "party.company.test", "company", company.id())
    }

    #[tokio::test]
    async fn save_bumps_the_stored_version() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::with(vec![company.clone()]);

        repository
            .save(&company, &action(&company), &[])
            .await
            .unwrap();

        assert_eq!(repository.stored(company.id()).unwrap().version(), 2);
    }

    #[tokio::test]
    async fn a_stale_version_is_a_conflict_that_writes_nothing() {
        let mut company = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::with(vec![company.clone()]);
        repository
            .save(&company, &action(&company), &[])
            .await
            .unwrap();
        company.rename("Segunda").unwrap();

        let stale = repository.save(&company, &action(&company), &[]).await;

        assert!(matches!(stale, Err(RepositoryError::Conflict(_))));
        assert_eq!(
            repository.stored(company.id()).unwrap().name(),
            "Cerealista Boa Safra"
        );
        assert_eq!(repository.actions().len(), 1);
    }

    #[tokio::test]
    async fn saving_an_unknown_company_is_a_conflict() {
        let company = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::default();

        assert!(matches!(
            repository.save(&company, &action(&company), &[]).await,
            Err(RepositoryError::Conflict(_))
        ));
    }

    #[tokio::test]
    async fn the_document_is_unique_among_active_companies_only() {
        let first = company_owned_by(Uuid::now_v7());
        let twin = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::default();
        repository.register(&first, &action(&first)).await.unwrap();

        assert!(matches!(
            repository.register(&twin, &action(&twin)).await,
            Err(RepositoryError::Conflict(_))
        ));

        let mut removed = first.clone();
        removed.remove();
        repository
            .save(&removed, &action(&removed), &[])
            .await
            .unwrap();
        assert!(repository.register(&twin, &action(&twin)).await.is_ok());
    }

    #[tokio::test]
    async fn a_user_cannot_be_an_active_member_twice() {
        let mut company = company_owned_by(Uuid::now_v7());
        let repository = FakeCompanyRepository::with(vec![company.clone()]);
        let user_id = Uuid::now_v7();
        company
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap();
        let first_member = company.active_member_of(user_id).unwrap().id();
        company.remove_member(first_member).unwrap();
        company
            .add_member(user_id, Role::Restricted, BTreeSet::new())
            .unwrap();

        assert!(
            repository
                .save(&company, &action(&company), &[])
                .await
                .is_ok()
        );
    }
}
