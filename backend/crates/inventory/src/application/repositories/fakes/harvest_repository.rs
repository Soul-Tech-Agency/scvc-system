use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeInventory, paginate};
use crate::application::repositories::{
    HarvestCost, HarvestFilter, HarvestRepository, Outcome, Refusal,
};
use crate::enterprise::entities::Harvest;
use crate::enterprise::value_objects::{Crop, MovementOrigin};

impl FakeInventory {
    fn save_harvest(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state.harvests.iter().any(|h| h.overlaps(harvest)) {
            return Ok(Outcome::Refused(Refusal::HarvestOverlap));
        }
        match state.harvests.iter_mut().find(|h| h.id() == harvest.id()) {
            Some(stored) => *stored = harvest.clone(),
            None => state.harvests.push(harvest.clone()),
        }
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }
}

#[async_trait]
impl HarvestRepository for FakeInventory {
    async fn find_by_id(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError> {
        Ok(self
            .harvest(id)
            .filter(|h| h.company_id() == company_id && h.deleted_at().is_none()))
    }

    async fn find_including_removed(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Harvest>, RepositoryError> {
        Ok(self.harvest(id).filter(|h| h.company_id() == company_id))
    }

    async fn find_containing(
        &self,
        company_id: Uuid,
        crop: Crop,
        date: NaiveDate,
    ) -> Result<Option<Harvest>, RepositoryError> {
        Ok(self
            .state()
            .harvests
            .iter()
            .filter(|h| {
                h.company_id() == company_id
                    && h.crop() == crop
                    && h.deleted_at().is_none()
                    && h.contains(date)
            })
            .max_by_key(|h| (h.starts_on(), h.id()))
            .cloned())
    }

    async fn exists_name(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().harvests.iter().any(|h| {
            h.company_id() == company_id
                && h.deleted_at().is_none()
                && h.name() == name
                && Some(h.id()) != except
        }))
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &HarvestFilter,
        page: &PageRequest,
    ) -> Result<Page<Harvest>, RepositoryError> {
        let mut harvests: Vec<Harvest> = self
            .state()
            .harvests
            .iter()
            .filter(|h| h.company_id() == company_id)
            .filter(|h| match &filter.ids {
                Some(ids) => ids.contains(&h.id()),
                None => h.deleted_at().is_none(),
            })
            .filter(|h| filter.crop.is_none_or(|c| h.crop() == c))
            .filter(|h| filter.date.is_none_or(|d| h.contains(d)))
            .cloned()
            .collect();
        harvests.sort_by_key(|h| std::cmp::Reverse((h.starts_on(), h.id())));
        Ok(paginate(harvests, page))
    }

    async fn register(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        self.save_harvest(harvest, action)
    }

    async fn update(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        self.save_harvest(harvest, action)
    }

    async fn remove(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state
            .balances
            .iter()
            .any(|(a, b)| a.harvest_id == Some(harvest.id()) && b.quantity != 0)
        {
            return Ok(Outcome::Refused(Refusal::HarvestHasStock));
        }
        if let Some(stored) = state.harvests.iter_mut().find(|h| h.id() == harvest.id()) {
            *stored = harvest.clone();
        }
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn purge(
        &self,
        harvest: &Harvest,
        action: &ActionPerformed,
    ) -> Result<Outcome<()>, RepositoryError> {
        let mut state = self.state();
        if state.movements.iter().any(|m| {
            m.used_in_harvest_id() == Some(harvest.id())
                || m.lines().iter().any(|l| l.harvest_id == Some(harvest.id()))
        }) {
            return Ok(Outcome::Refused(Refusal::HarvestInUse));
        }
        state.harvests.retain(|h| h.id() != harvest.id());
        state.record(action, &[]);
        Ok(Outcome::Done(()))
    }

    async fn costs(
        &self,
        company_id: Uuid,
        harvest_id: Uuid,
    ) -> Result<Vec<HarvestCost>, RepositoryError> {
        let state = self.state();
        let used: Vec<Uuid> = state
            .movements
            .iter()
            .filter(|m| {
                m.company_id() == company_id
                    && m.used_in_harvest_id() == Some(harvest_id)
                    && matches!(m.kind(), MovementKind::Exit | MovementKind::Loss)
            })
            .map(|m| m.id())
            .collect();
        let mut totals: BTreeMap<Uuid, (i64, i64)> = BTreeMap::new();
        for movement in state.movements.iter().filter(|m| {
            used.contains(&m.id())
                || matches!(m.origin(), MovementOrigin::Reversal(id) if used.contains(&id))
        }) {
            for line in movement.lines() {
                let total = totals.entry(line.product_id).or_default();
                total.0 -= line.quantity;
                total.1 -= line.cost;
            }
        }
        Ok(totals
            .into_iter()
            .map(|(product_id, (quantity, cost))| HarvestCost {
                product_id,
                quantity,
                cost,
            })
            .collect())
    }
}
