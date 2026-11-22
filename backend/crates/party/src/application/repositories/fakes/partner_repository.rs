use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, EventEnvelope};
use shared_kernel::value_objects::Document;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeParty, paginate};
use crate::application::repositories::{PartnerFilter, PartnerRepository};
use crate::enterprise::entities::Partner;

fn matches(partner: &Partner, filter: &PartnerFilter) -> bool {
    let by_type = filter
        .partner_type
        .is_none_or(|t| partner.types().contains(&t));
    let by_search = match (&filter.name, &filter.document_prefix) {
        (None, None) => true,
        (name, prefix) => {
            name.as_deref()
                .is_some_and(|n| partner.normalized_name().contains(n))
                || prefix
                    .as_deref()
                    .is_some_and(|p| partner.document().as_str().starts_with(p))
        }
    };
    by_type && by_search
}

#[async_trait]
impl PartnerRepository for FakeParty {
    async fn exists_document(
        &self,
        company_id: Uuid,
        document: &Document,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().partners.iter().any(|p| {
            p.company_id() == company_id
                && p.deleted_at().is_none()
                && p.document() == document
                && Some(p.id()) != except
        }))
    }

    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError> {
        Ok(self
            .partner(id)
            .filter(|p| p.company_id() == company_id && p.deleted_at().is_none()))
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Partner>, RepositoryError> {
        Ok(self.partner(id).filter(|p| p.company_id() == company_id))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &PartnerFilter,
        page: &PageRequest,
    ) -> Result<Page<Partner>, RepositoryError> {
        let mut partners: Vec<Partner> = self
            .state()
            .partners
            .iter()
            .filter(|p| p.company_id() == company_id)
            .filter(|p| match &filter.ids {
                Some(ids) => ids.contains(&p.id()),
                None => p.deleted_at().is_none(),
            })
            .filter(|p| matches(p, filter))
            .cloned()
            .collect();
        partners.sort_by_key(|p| std::cmp::Reverse((p.created_at(), p.id())));
        Ok(paginate(partners, page))
    }

    async fn register(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        state.partners.push(partner.clone());
        state.record(action, &[]);
        Ok(())
    }

    async fn update(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        if let Some(stored) = state.partners.iter_mut().find(|p| p.id() == partner.id()) {
            *stored = partner.clone();
        }
        state.record(action, &[]);
        Ok(())
    }

    async fn purge(
        &self,
        partner: &Partner,
        action: &ActionPerformed,
        events: &[EventEnvelope],
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        state.partners.retain(|p| p.id() != partner.id());
        state.record(action, events);
        Ok(())
    }
}
