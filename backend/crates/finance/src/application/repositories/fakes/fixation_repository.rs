use std::collections::HashMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::fixation_repository::FixationRepository;
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;

#[async_trait]
impl FixationRepository for FakeFinance {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Fixation>, RepositoryError> {
        Ok(self
            .state()
            .fixations
            .iter()
            .find(|fixation| fixation.company_id() == company_id && fixation.id() == id)
            .cloned())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Fixation>, RepositoryError> {
        Ok(self
            .state()
            .fixations
            .iter()
            .filter(|fixation| fixation.company_id() == company_id && ids.contains(&fixation.id()))
            .cloned()
            .collect())
    }

    async fn of_contract(
        &self,
        company_id: Uuid,
        contract_id: Uuid,
    ) -> Result<Vec<Fixation>, RepositoryError> {
        let mut fixations: Vec<Fixation> = self
            .state()
            .fixations
            .iter()
            .filter(|fixation| {
                fixation.company_id() == company_id && fixation.contract_id() == contract_id
            })
            .cloned()
            .collect();
        fixations
            .sort_by_key(|fixation| (fixation.fixed_on(), fixation.created_at(), fixation.id()));
        Ok(fixations)
    }

    async fn list(
        &self,
        company_id: Uuid,
        contract_id: Option<Uuid>,
        page: &PageRequest,
    ) -> Result<Page<Fixation>, RepositoryError> {
        let mut fixations: Vec<Fixation> = self
            .state()
            .fixations
            .iter()
            .filter(|fixation| {
                fixation.company_id() == company_id
                    && contract_id.is_none_or(|id| fixation.contract_id() == id)
            })
            .cloned()
            .collect();
        fixations.sort_by_key(|fixation| {
            std::cmp::Reverse((fixation.fixed_on(), fixation.created_at(), fixation.id()))
        });
        Ok(paginate(fixations, page))
    }

    async fn used(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, RepositoryError> {
        let state = self.state();
        let mut used = HashMap::new();
        for sale in state.sales.iter().filter(|sale| {
            sale.company_id() == company_id && sale.status() != CommercialStatus::Canceled
        }) {
            for item in sale.items() {
                if let Some(fixation_id) = item.fixation_id()
                    && ids.contains(&fixation_id)
                {
                    *used.entry(fixation_id).or_insert(0) += item.quantity();
                }
            }
        }
        Ok(used)
    }
}
