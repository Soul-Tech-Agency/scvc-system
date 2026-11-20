use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::Document;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeParty, paginate};
use crate::application::repositories::CompanyRepository;
use crate::enterprise::entities::Company;

#[async_trait]
impl CompanyRepository for FakeParty {
    async fn exists_document(&self, document: &Document) -> Result<bool, RepositoryError> {
        Ok(self
            .state()
            .companies
            .iter()
            .any(|c| c.deleted_at().is_none() && c.document() == document))
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<Company>, RepositoryError> {
        Ok(self.company(id).filter(|c| c.deleted_at().is_none()))
    }

    async fn find_by_user(&self, user_id: Uuid) -> Result<Vec<Company>, RepositoryError> {
        Ok(self
            .state()
            .companies
            .iter()
            .filter(|c| c.members().iter().any(|m| m.user_id() == user_id))
            .cloned()
            .collect())
    }

    async fn list_by_member(
        &self,
        user_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<Company>, RepositoryError> {
        let mut companies: Vec<Company> = self
            .state()
            .companies
            .iter()
            .filter(|c| {
                c.deleted_at().is_none()
                    && c
                        .members()
                        .iter()
                        .any(|m| m.user_id() == user_id && m.is_active())
            })
            .cloned()
            .collect();
        companies.sort_by(|a, b| (b.created_at(), b.id()).cmp(&(a.created_at(), a.id())));
        Ok(paginate(companies, page))
    }

    async fn register(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        state.companies.push(company.clone());
        state.record(action, events);
        Ok(())
    }

    async fn save(
        &self,
        company: &Company,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        state.save_company(company)?;
        state.record(action, events);
        Ok(())
    }
}
